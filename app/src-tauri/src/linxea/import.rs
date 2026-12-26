//! The import of an export of Linxea in two steps, as for XTB: `preview` says what would be added
//! and writes nothing, `commit` writes it in one transaction. The file is read again at each
//! step: nothing of it is kept in between, nor its name afterwards.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;

use crate::broker::catalogue::{LINXEA, LINXEA_CONNECTION};
use crate::db::insurance::{self, Contract};
use crate::db::{connections, repo};
use crate::error::AppError;
use crate::views::insurance::{masked, opening};
use crate::workbook::invalid;

use super::read;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinePreview {
    pub name: String,
    pub isin: Option<String>,
    pub units: Option<f64>,
    pub price: Option<f64>,
    pub amount: f64,
}

/// What the file says of one contract.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractPreview {
    pub product: String,
    pub number: String,
    pub day: NaiveDate,
    /// Vigie already has a statement of that day: it would be replaced.
    pub replaces: bool,
    /// The latest statement Vigie has, when it is later than this one.
    pub later: Option<NaiveDate>,
    pub opened_on: Option<NaiveDate>,
    pub lines: Vec<LinePreview>,
    pub total: f64,
}

fn known(conn: &Connection, number: &str) -> Result<Option<Contract>, AppError> {
    Ok(insurance::contracts_of(conn, LINXEA_CONNECTION)?
        .into_iter()
        .find(|contract| contract.number == number))
}

pub fn preview(
    conn: &Connection,
    bytes: &[u8],
    today: NaiveDate,
) -> Result<Vec<ContractPreview>, AppError> {
    read(bytes, today)?
        .into_iter()
        .map(|read| {
            let day = read.statement.day;
            let known = known(conn, &read.number)?;
            let (replaces, last) = match &known {
                Some(contract) => (
                    insurance::has_statement(conn, contract.id, day)?,
                    insurance::statements_of(conn, contract.id)?
                        .last()
                        .map(|statement| statement.day),
                ),
                None => (false, None),
            };
            Ok(ContractPreview {
                product: read.product,
                number: masked(&read.number),
                day,
                replaces,
                later: last.filter(|last| *last > day),
                opened_on: known.and_then(|contract| contract.opened_on),
                total: read.statement.total(),
                lines: read
                    .statement
                    .lines
                    .into_iter()
                    .map(|line| LinePreview {
                        name: line.name,
                        isin: line.isin,
                        units: line.units.map(|units| units.count),
                        price: line.units.map(|units| units.price),
                        amount: line.amount,
                    })
                    .collect(),
            })
        })
        .collect()
}

/// Adds the statements of the file, all of them or none. `replace` agrees to lose the one of the
/// same day. `openings` holds the day each contract was opened, in the order of the preview.
pub fn commit(
    conn: &mut Connection,
    bytes: &[u8],
    replace: bool,
    openings: &[Option<NaiveDate>],
    now: i64,
    today: NaiveDate,
) -> Result<(), AppError> {
    let contracts = read(bytes, today)?;
    let tx = conn.transaction()?;
    connections::ensure(&tx, LINXEA_CONNECTION, LINXEA, "Linxea", "LIVE", now)?;
    for (at, contract) in contracts.iter().enumerate() {
        let id =
            insurance::contract_save(&tx, LINXEA_CONNECTION, &contract.number, &contract.product)?;
        if !replace && insurance::has_statement(&tx, id, contract.statement.day)? {
            return Err(invalid(
                "Un relevé du même jour est déjà dans Vigie. Rien n'est ajouté.",
            ));
        }
        insurance::statement_save(&tx, id, &contract.statement, now)?;
        if let Some(day) = openings.get(at).copied().flatten() {
            insurance::set_opened_on(&tx, id, Some(opening(day, today)?))?;
        }
        // The search of a price needs the instrument; the one Vigie knows is left as it is.
        for line in &contract.statement.lines {
            if let Some(isin) = &line.isin {
                if repo::instrument_get(&tx, isin)?.is_none() {
                    let etf = line.name.split_whitespace().any(|word| word == "ETF");
                    repo::instrument_seed(
                        &tx,
                        isin,
                        &line.name,
                        if etf { "ETF" } else { "OTHER" },
                    )?;
                }
            }
        }
    }
    insurance::stamp(&tx, LINXEA_CONNECTION, now)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{imports, Db};
    use crate::views::insurance::insurance_of;

    const NOW: i64 = 1_798_200_000;

    fn sample(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/linxea-samples")
            .join(name);
        std::fs::read(path).unwrap()
    }

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn today() -> NaiveDate {
        day("2026-12-25")
    }

    fn add(conn: &mut Connection, name: &str, replace: bool) -> Result<(), AppError> {
        commit(conn, &sample(name), replace, &[], NOW, today())
    }

    /// By its name: the order of the list follows the clock.
    fn linxea(conn: &Connection) -> connections::ConnectionRow {
        let mut rows = connections::list(conn).unwrap().into_iter();
        rows.find(|row| row.id == LINXEA_CONNECTION).unwrap()
    }

    fn value(conn: &Connection) -> f64 {
        let view = insurance_of(conn, LINXEA_CONNECTION).unwrap().unwrap();
        (view.value * 100.0).round() / 100.0
    }

    #[tokio::test]
    async fn a_statement_is_previewed_then_added() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let bytes = sample("complet.xlsx");
            let found = preview(conn, &bytes, today())?;
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].number, "•••0002");
            assert_eq!(found[0].lines.len(), 4);
            assert!(!found[0].replaces && found[0].later.is_none());
            // Nothing was written.
            assert!(insurance_of(conn, LINXEA_CONNECTION)?.is_none());
            assert_eq!(connections::list(conn)?.len(), 1);

            let opened = [Some(day("2021-05-14"))];
            commit(conn, &bytes, false, &opened, NOW, today())?;
            assert!((value(conn) - found[0].total).abs() < 0.005);
            let row = linxea(conn);
            assert_eq!((row.id.as_str(), row.last_sync_at), ("linxea", Some(NOW)));
            // 18 December 2026 at noon.
            assert_eq!(row.data_as_of, Some(1_797_595_200));
            assert_eq!(
                preview(conn, &bytes, today())?[0].opened_on,
                Some(day("2021-05-14"))
            );
            // Nothing entered the tables of the other brokers.
            for table in ["accounts", "transactions", "broker_positions"] {
                let count: i64 =
                    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })?;
                assert_eq!(count, 0, "{table}");
            }
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_same_day_is_only_replaced_when_agreed() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            add(conn, "complet.xlsx", false)?;
            let before = value(conn);
            assert!(preview(conn, &sample("meme-jour.xlsx"), today())?[0].replaces);
            assert!(add(conn, "meme-jour.xlsx", false).is_err());
            assert_eq!(value(conn), before);
            add(conn, "meme-jour.xlsx", true)?;
            // 70 units instead of 62.41837.
            assert!((value(conn) - before - (7689.5 - 6856.66)).abs() < 0.005);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_older_statement_adds_a_point_and_changes_nothing_else() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            add(conn, "complet.xlsx", false)?;
            let before = value(conn);
            let found = preview(conn, &sample("avant.xlsx"), today())?;
            assert_eq!(found[0].later, Some(day("2026-12-18")));
            add(conn, "avant.xlsx", false)?;
            assert_eq!(value(conn), before);
            let view = insurance_of(conn, LINXEA_CONNECTION)?.unwrap();
            assert_eq!(view.contracts[0].statements.len(), 2);
            assert_eq!(view.contracts[0].day, day("2026-12-18"));
            assert_eq!(linxea(conn).data_as_of, Some(1_797_595_200));
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_refused_file_and_a_removal_leave_the_rest_alone() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            assert!(add(conn, "montant-faux.xlsx", false).is_err());
            // A wrong day of opening refuses everything.
            let tomorrow = [Some(day("2026-12-26"))];
            assert!(commit(
                conn,
                &sample("complet.xlsx"),
                false,
                &tomorrow,
                NOW,
                today()
            )
            .is_err());
            assert_eq!(connections::list(conn)?.len(), 1);

            conn.execute_batch(
                "INSERT INTO accounts(id, kind, label) VALUES('ACC', 'PEA', 'PEA');
                 INSERT INTO broker_positions(account_id, isin, qty, synced_at)
                 VALUES('ACC', 'IE00B4L5Y983', 3, 1);",
            )?;
            add(conn, "deux-contrats.xlsx", false)?;
            assert_eq!(
                insurance_of(conn, LINXEA_CONNECTION)?
                    .unwrap()
                    .contracts
                    .len(),
                2
            );
            imports::remove(conn, LINXEA_CONNECTION)?;
            assert!(insurance_of(conn, LINXEA_CONNECTION)?.is_none());
            assert_eq!(connections::list(conn)?.len(), 1);
            let kept: i64 = conn.query_row("SELECT count(*) FROM broker_positions", [], |row| {
                row.get(0)
            })?;
            assert_eq!(kept, 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
