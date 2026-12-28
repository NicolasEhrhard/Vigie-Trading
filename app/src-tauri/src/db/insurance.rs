//! The contracts of life insurance and their statements (PLAN-14 D1): what version 13 stores. The
//! calculations of the other brokers read none of it.
//!
//! The functions take a connection: an import calls them inside one transaction.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::domain::insurance::{Kind, Line, Movement, OpKind, Operation, Units};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq)]
pub struct Contract {
    pub id: i64,
    pub number: String,
    pub product: String,
    pub opened_on: Option<NaiveDate>,
}

/// A statement of a contract, with its lines in the order of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub day: NaiveDate,
    pub lines: Vec<Line>,
}

impl Statement {
    pub fn total(&self) -> f64 {
        self.lines.iter().map(|line| line.amount).sum()
    }
}

fn day_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<NaiveDate>> {
    let text: Option<String> = row.get(column)?;
    Ok(text.and_then(|text| text.parse().ok()))
}

/// The contracts of a connection, in the order they were first read.
pub fn contracts_of(conn: &Connection, connection: &str) -> Result<Vec<Contract>, AppError> {
    let rows = conn
        .prepare(
            "SELECT id, number, product, opened_on FROM ins_contracts
             WHERE connection_id = ?1 ORDER BY id",
        )?
        .query_map([connection], |row| {
            Ok(Contract {
                id: row.get(0)?,
                number: row.get(1)?,
                product: row.get(2)?,
                opened_on: day_at(row, 3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Creates a contract, or takes the name its product has now. Returns its identifier.
pub fn contract_save(
    conn: &Connection,
    connection: &str,
    number: &str,
    product: &str,
) -> Result<i64, AppError> {
    let id = conn.query_row(
        "INSERT INTO ins_contracts(connection_id, number, product) VALUES(?1, ?2, ?3)
         ON CONFLICT(connection_id, number) DO UPDATE SET product = excluded.product
         RETURNING id",
        params![connection, number, product],
        |row| row.get(0),
    )?;
    Ok(id)
}

/// The day a contract was opened, or `None` to forget it.
pub fn set_opened_on(
    conn: &Connection,
    contract: i64,
    opened_on: Option<NaiveDate>,
) -> Result<(), AppError> {
    let changed = conn.execute(
        "UPDATE ins_contracts SET opened_on = ?2 WHERE id = ?1",
        params![contract, opened_on.map(|day| day.to_string())],
    )?;
    if changed == 0 {
        return Err(AppError::Invalid("Contrat inconnu.".into()));
    }
    Ok(())
}

/// Whether a contract has a statement of this day.
pub fn has_statement(conn: &Connection, contract: i64, day: NaiveDate) -> Result<bool, AppError> {
    let found = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM ins_statements WHERE contract_id = ?1 AND day = ?2)",
        params![contract, day.to_string()],
        |row| row.get(0),
    )?;
    Ok(found)
}

/// Writes a statement in place of the one of the same day, if any. The others stay.
pub fn statement_save(
    conn: &Connection,
    contract: i64,
    statement: &Statement,
    now: i64,
) -> Result<(), AppError> {
    let day = statement.day.to_string();
    let before: Option<i64> = conn
        .query_row(
            "SELECT id FROM ins_statements WHERE contract_id = ?1 AND day = ?2",
            params![contract, day],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(before) = before {
        conn.execute("DELETE FROM ins_lines WHERE statement_id = ?1", [before])?;
        conn.execute("DELETE FROM ins_statements WHERE id = ?1", [before])?;
    }
    conn.execute(
        "INSERT INTO ins_statements(contract_id, day, imported_at) VALUES(?1, ?2, ?3)",
        params![contract, day, now],
    )?;
    let id = conn.last_insert_rowid();
    for (rank, line) in statement.lines.iter().enumerate() {
        conn.execute(
            "INSERT INTO ins_lines(statement_id, rank, name, isin, kind, units, price, price_day,
                                   amount, cost)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                rank as i64,
                line.name,
                line.isin,
                line.kind.as_str(),
                line.units.map(|units| units.count),
                line.units.map(|units| units.price),
                line.units.map(|units| units.day.to_string()),
                line.amount,
                line.cost,
            ],
        )?;
    }
    Ok(())
}

/// The statements of a contract, the oldest first.
pub fn statements_of(conn: &Connection, contract: i64) -> Result<Vec<Statement>, AppError> {
    let mut found: BTreeMap<NaiveDate, Vec<Line>> = BTreeMap::new();
    let mut query = conn.prepare(
        "SELECT s.day, l.name, l.isin, l.kind, l.units, l.price, l.price_day, l.amount, l.cost
         FROM ins_statements s JOIN ins_lines l ON l.statement_id = s.id
         WHERE s.contract_id = ?1 ORDER BY s.day, l.rank",
    )?;
    let mut rows = query.query([contract])?;
    while let Some(row) = rows.next()? {
        let Some(day) = day_at(row, 0)? else { continue };
        let kind: String = row.get(3)?;
        let units: (Option<f64>, Option<f64>, Option<NaiveDate>) =
            (row.get(4)?, row.get(5)?, day_at(row, 6)?);
        found.entry(day).or_default().push(Line {
            name: row.get(1)?,
            isin: row.get(2)?,
            // The table accepts no other kind.
            kind: Kind::of(&kind).unwrap_or(Kind::Fund),
            units: match units {
                (Some(count), Some(price), Some(day)) => Some(Units { count, price, day }),
                _ => None,
            },
            amount: row.get(7)?,
            cost: row.get(8)?,
        });
    }
    Ok(found
        .into_iter()
        .map(|(day, lines)| Statement { day, lines })
        .collect())
}

/// Writes the operations of a contract in place of those it had.
pub fn operations_replace(
    conn: &Connection,
    contract: i64,
    operations: &[Operation],
) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM ins_movements WHERE contract_id = ?1",
        [contract],
    )?;
    conn.execute(
        "DELETE FROM ins_operations WHERE contract_id = ?1",
        [contract],
    )?;
    for (rank, operation) in operations.iter().enumerate() {
        conn.execute(
            "INSERT INTO ins_operations(contract_id, rank, day, kind, label, gross)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                contract,
                rank as i64,
                operation.day.to_string(),
                operation.kind.as_str(),
                operation.label,
                operation.gross,
            ],
        )?;
        for (at, movement) in operation.movements.iter().enumerate() {
            conn.execute(
                "INSERT INTO ins_movements(contract_id, operation_rank, rank, name, isin, amount,
                                           price, units, day)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    contract,
                    rank as i64,
                    at as i64,
                    movement.name,
                    movement.isin,
                    movement.amount,
                    movement.price,
                    movement.units,
                    movement.day.to_string(),
                ],
            )?;
        }
    }
    Ok(())
}

/// The operations of a contract, the oldest first; empty before its first statement of situation.
pub fn operations_of(conn: &Connection, contract: i64) -> Result<Vec<Operation>, AppError> {
    let mut found: BTreeMap<i64, Operation> = BTreeMap::new();
    let mut query = conn.prepare(
        "SELECT rank, day, kind, label, gross FROM ins_operations WHERE contract_id = ?1",
    )?;
    let mut rows = query.query([contract])?;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(2)?;
        // The table accepts no other kind.
        let (Some(day), Some(kind)) = (day_at(row, 1)?, OpKind::of(&kind)) else {
            continue;
        };
        let operation = Operation {
            day,
            kind,
            label: row.get(3)?,
            gross: row.get(4)?,
            movements: Vec::new(),
        };
        found.insert(row.get(0)?, operation);
    }
    let mut query = conn.prepare(
        "SELECT operation_rank, name, isin, amount, price, units, day FROM ins_movements
         WHERE contract_id = ?1 ORDER BY operation_rank, rank",
    )?;
    let mut rows = query.query([contract])?;
    while let Some(row) = rows.next()? {
        let Some(day) = day_at(row, 6)? else { continue };
        if let Some(operation) = found.get_mut(&row.get(0)?) {
            operation.movements.push(Movement {
                name: row.get(1)?,
                isin: row.get(2)?,
                amount: row.get(3)?,
                price: row.get(4)?,
                units: row.get(5)?,
                day,
            });
        }
    }
    Ok(found.into_values().collect())
}

/// Dates the connection from its contract read the longest ago: a later file may leave one out.
pub fn stamp(conn: &Connection, connection: &str, now: i64) -> Result<(), AppError> {
    // Noon, so that the day is the same in Paris.
    conn.execute(
        "UPDATE connections SET last_sync_at = ?2, data_as_of = (
           SELECT CAST(strftime('%s', MIN(last) || ' 12:00:00') AS INTEGER) FROM (
             SELECT MAX(s.day) AS last FROM ins_statements s
             JOIN ins_contracts c ON c.id = s.contract_id
             WHERE c.connection_id = ?1 GROUP BY c.id))
         WHERE id = ?1",
        params![connection, now],
    )?;
    Ok(())
}

/// Erases the contracts of a connection, their statements and their operations.
pub fn forget(conn: &Connection, connection: &str) -> Result<(), AppError> {
    for statement in [
        "DELETE FROM ins_movements WHERE contract_id IN (
           SELECT id FROM ins_contracts WHERE connection_id = ?1)",
        "DELETE FROM ins_operations WHERE contract_id IN (
           SELECT id FROM ins_contracts WHERE connection_id = ?1)",
        "DELETE FROM ins_lines WHERE statement_id IN (
           SELECT s.id FROM ins_statements s JOIN ins_contracts c ON c.id = s.contract_id
           WHERE c.connection_id = ?1)",
        "DELETE FROM ins_statements WHERE contract_id IN (
           SELECT id FROM ins_contracts WHERE connection_id = ?1)",
        "DELETE FROM ins_contracts WHERE connection_id = ?1",
    ] {
        conn.execute(statement, [connection])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn statement(on: &str, amount: f64) -> Statement {
        let fund = Line {
            name: "Fonds inventé".into(),
            isin: Some("IE00B4L5Y983".into()),
            kind: Kind::Fund,
            units: Some(Units {
                count: amount / 10.0,
                price: 10.0,
                day: day(on),
            }),
            amount,
            cost: Some(9.0),
        };
        let euros = Line {
            name: "Fonds en euros inventé".into(),
            isin: None,
            kind: Kind::Euro,
            units: None,
            amount: 500.0,
            cost: None,
        };
        Statement {
            day: day(on),
            // The same fund on two lines.
            lines: vec![fund.clone(), euros, fund],
        }
    }

    #[tokio::test]
    async fn statements_are_kept_apart_and_come_back_as_written() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let id = contract_save(conn, "linxea", "1", "Contrat inventé")?;
            let other = contract_save(conn, "autre", "1", "Contrat inventé")?;
            assert_ne!(id, other);
            assert_eq!(contract_save(conn, "linxea", "1", "Nouveau nom")?, id);
            statement_save(conn, id, &statement("2026-12-18", 1000.0), 5)?;
            statement_save(conn, id, &statement("2026-09-18", 800.0), 6)?;
            statement_save(conn, other, &statement("2026-01-01", 1.0), 6)?;
            assert_eq!(
                statements_of(conn, id)?,
                [
                    statement("2026-09-18", 800.0),
                    statement("2026-12-18", 1000.0)
                ]
            );
            // The same day again: replaced, and the other stays.
            assert!(has_statement(conn, id, day("2026-12-18"))?);
            statement_save(conn, id, &statement("2026-12-18", 1100.0), 7)?;
            let kept = statements_of(conn, id)?;
            assert_eq!(kept.len(), 2);
            assert_eq!(kept[1].total(), 2700.0);

            set_opened_on(conn, id, Some(day("2021-05-14")))?;
            assert!(set_opened_on(conn, 99, None).is_err());
            let contracts = contracts_of(conn, "linxea")?;
            assert_eq!(contracts.len(), 1);
            assert_eq!(contracts[0].product, "Nouveau nom");
            assert_eq!(contracts[0].opened_on, Some(day("2021-05-14")));

            forget(conn, "linxea")?;
            assert!(contracts_of(conn, "linxea")?.is_empty());
            assert_eq!(statements_of(conn, other)?.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
