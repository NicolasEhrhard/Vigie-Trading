//! The import of a statement of situation of Linxea in two steps: `preview` says what would be
//! added and writes nothing, `commit` writes it in one transaction. The file is read again at each
//! step: nothing of it is kept in between, nor its name afterwards.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;

use crate::broker::catalogue::{LINXEA, LINXEA_CONNECTION};
use crate::db::insurance::{self, Contract};
use crate::db::{connections, repo};
use crate::domain::insurance::{self as figures, Operation};
use crate::error::AppError;
use crate::views::insurance::masked;
use crate::workbook::invalid;

use super::{read, Read};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinePreview {
    pub name: String,
    pub isin: Option<String>,
    pub units: Option<f64>,
    pub price: Option<f64>,
    pub amount: f64,
}

/// What the file says of its contract.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractPreview {
    pub product: String,
    pub number: String,
    pub day: NaiveDate,
    pub opened_on: NaiveDate,
    /// How many operations it lists.
    pub operations: usize,
    pub paid: f64,
    pub fees: f64,
    /// The latest statement Vigie has, when it is later than this one.
    pub later: Option<NaiveDate>,
    pub lines: Vec<LinePreview>,
    pub total: f64,
}

fn known(conn: &Connection, number: &str) -> Result<Option<Contract>, AppError> {
    Ok(insurance::contracts_of(conn, LINXEA_CONNECTION)?
        .into_iter()
        .find(|contract| contract.number == number))
}

/// A statement lists every operation since the start: one that lacks some of those Vigie has is
/// an older one, or not the same contract (D4).
fn check_nothing_is_lost(conn: &Connection, read: &Read) -> Result<(), AppError> {
    let Some(contract) = known(conn, &read.number)? else {
        return Ok(());
    };
    let same = |a: &Operation, b: &Operation| {
        a.day == b.day && a.label == b.label && (a.gross - b.gross).abs() < 0.005
    };
    let mut left: Vec<&Operation> = read.operations.iter().collect();
    for kept in insurance::operations_of(conn, contract.id)? {
        let Some(at) = left.iter().position(|one| same(one, &kept)) else {
            return Err(invalid(
                "Ce relevé ne contient pas toutes les opérations que Vigie connaît : il est sans doute plus ancien. Rien n'est ajouté.",
            ));
        };
        left.remove(at);
    }
    Ok(())
}

pub fn preview(
    conn: &Connection,
    bytes: &[u8],
    today: NaiveDate,
) -> Result<ContractPreview, AppError> {
    let read = read(bytes, today)?;
    check_nothing_is_lost(conn, &read)?;
    let later = match known(conn, &read.number)? {
        Some(contract) => insurance::statements_of(conn, contract.id)?
            .last()
            .map(|statement| statement.day)
            .filter(|last| *last > read.statement.day),
        None => None,
    };
    Ok(ContractPreview {
        number: masked(&read.number),
        product: read.product,
        day: read.statement.day,
        opened_on: read.opened_on,
        operations: read.operations.len(),
        paid: figures::paid(&read.operations),
        fees: figures::fees(&read.operations)
            .iter()
            .map(|(_, amount)| amount)
            .sum(),
        later,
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
}

/// The search of a price needs the instrument; the one Vigie knows is left as it is.
fn seed(conn: &Connection, isin: &str, name: &str) -> Result<(), AppError> {
    if repo::instrument_get(conn, isin)?.is_none() {
        let etf = name.split_whitespace().any(|word| word == "ETF");
        repo::instrument_seed(conn, isin, name, if etf { "ETF" } else { "OTHER" })?;
    }
    Ok(())
}

/// Adds the statement of the file and its operations, all or nothing.
pub fn commit(
    conn: &mut Connection,
    bytes: &[u8],
    now: i64,
    today: NaiveDate,
) -> Result<(), AppError> {
    let read = read(bytes, today)?;
    let tx = conn.transaction()?;
    check_nothing_is_lost(&tx, &read)?;
    connections::ensure(&tx, LINXEA_CONNECTION, LINXEA, "Linxea", "LIVE", now)?;
    let id = insurance::contract_save(&tx, LINXEA_CONNECTION, &read.number, &read.product)?;
    insurance::statement_save(&tx, id, &read.statement, now)?;
    insurance::operations_replace(&tx, id, &read.operations)?;
    insurance::set_opened_on(&tx, id, Some(read.opened_on))?;
    for line in &read.statement.lines {
        if let Some(isin) = &line.isin {
            seed(&tx, isin, &line.name)?;
        }
    }
    for movement in read.operations.iter().flat_map(|one| &one.movements) {
        if let Some(isin) = &movement.isin {
            seed(&tx, isin, &movement.name)?;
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

    fn add(conn: &mut Connection, name: &str) -> Result<(), AppError> {
        commit(conn, &sample(name), NOW, today())
    }

    /// By its name: the order of the list follows the clock.
    fn linxea(conn: &Connection) -> connections::ConnectionRow {
        let mut rows = connections::list(conn).unwrap().into_iter();
        rows.find(|row| row.id == LINXEA_CONNECTION).unwrap()
    }

    fn cents(value: f64) -> f64 {
        (value * 100.0).round() / 100.0
    }

    #[tokio::test]
    async fn a_statement_is_previewed_then_added() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let bytes = sample("releve.pdf");
            let found = preview(conn, &bytes, today())?;
            assert_eq!(found.number, "•••0002");
            assert_eq!((found.operations, found.lines.len()), (8, 1));
            assert_eq!(found.opened_on, day("2026-03-03"));
            assert_eq!((cents(found.paid), cents(found.fees)), (1400.0, 5.32));
            // Nothing was written.
            assert!(insurance_of(conn, LINXEA_CONNECTION)?.is_none());
            assert_eq!(connections::list(conn)?.len(), 1);

            commit(conn, &bytes, NOW, today())?;
            let view = insurance_of(conn, LINXEA_CONNECTION)?.unwrap();
            assert_eq!(cents(view.value), 1564.76);
            let contract = &view.contracts[0];
            assert_eq!(contract.opened_on, Some(day("2026-03-03")));
            assert_eq!(contract.eight_years, Some(day("2034-03-03")));
            let account = contract.account.as_ref().unwrap();
            assert_eq!((account.paid, account.withdrawn), (1400.0, 0.0));
            assert_eq!(cents(account.gain.amount), 164.76);
            assert_eq!(cents(view.account.as_ref().unwrap().amount), 164.76);
            let row = linxea(conn);
            assert_eq!((row.id.as_str(), row.last_sync_at), ("linxea", Some(NOW)));
            // Nothing entered the tables of the other brokers.
            for table in ["accounts", "transactions", "broker_positions"] {
                let count: i64 =
                    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })?;
                assert_eq!(count, 0, "{table}");
            }
            // The same file again changes nothing.
            add(conn, "releve.pdf")?;
            let again = insurance_of(conn, LINXEA_CONNECTION)?.unwrap();
            assert_eq!(again.contracts, view.contracts);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_older_statement_is_refused_and_a_later_one_taken() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            add(conn, "avant.pdf")?;
            add(conn, "releve.pdf")?;
            let kept = insurance_of(conn, LINXEA_CONNECTION)?.unwrap();
            assert_eq!(kept.contracts[0].statements.len(), 2);
            assert!(preview(conn, &sample("avant.pdf"), today()).is_err());
            assert!(add(conn, "avant.pdf").is_err());
            assert_eq!(insurance_of(conn, LINXEA_CONNECTION)?.unwrap(), kept);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_refused_file_and_a_removal_leave_the_rest_alone() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            assert!(add(conn, "rachat.pdf").is_err());
            assert_eq!(connections::list(conn)?.len(), 1);

            conn.execute_batch(
                "INSERT INTO accounts(id, kind, label) VALUES('ACC', 'PEA', 'PEA');
                 INSERT INTO broker_positions(account_id, isin, qty, synced_at)
                 VALUES('ACC', 'IE00B4L5Y983', 3, 1);",
            )?;
            add(conn, "releve.pdf")?;
            add(conn, "autre-contrat.pdf")?;
            let view = insurance_of(conn, LINXEA_CONNECTION)?.unwrap();
            assert_eq!(view.contracts.len(), 2);
            imports::remove(conn, LINXEA_CONNECTION)?;
            assert!(insurance_of(conn, LINXEA_CONNECTION)?.is_none());
            assert_eq!(connections::list(conn)?.len(), 1);
            for (table, rows) in [
                ("broker_positions", 1),
                ("ins_operations", 0),
                ("ins_movements", 0),
            ] {
                let count: i64 =
                    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })?;
                assert_eq!(count, rows, "{table}");
            }
            Ok(())
        })
        .await
        .unwrap();
    }
}
