//! What comes from a file the user gives (PLAN-11): the operations already read, the files, and
//! their removal.

use rusqlite::{params, Connection, OptionalExtension};

use crate::broker::model::BrokerOperation;
use crate::db::insurance;
use crate::error::AppError;

/// Two figures of the file closer than this are the same.
const SAME: f64 = 1e-6;

pub struct FileImport {
    pub connection: String,
    /// `accounts.id`.
    pub account: String,
    /// Days, `YYYY-MM-DD`.
    pub from: String,
    pub to: String,
    pub positions_at: i64,
    pub imported_at: i64,
    pub fingerprint: String,
    pub added: usize,
}

/// Whether the operation Vigie has under this identifier says the same; `None` when it has none.
pub fn same_operation(
    conn: &Connection,
    operation: &BrokerOperation,
) -> Result<Option<bool>, AppError> {
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    let same = conn
        .query_row(
            "SELECT ts, kind, flow, shares, amount, fee, tax FROM transactions WHERE id = ?1",
            [&operation.id],
            |row| {
                let shares: Option<f64> = row.get(3)?;
                Ok(row.get::<_, i64>(0)? == operation.ts
                    && row.get::<_, String>(1)? == operation.kind.as_str()
                    && row.get::<_, String>(2)? == operation.flow.as_str()
                    && shares.is_some() == operation.quantity.is_some()
                    && near(
                        shares.unwrap_or_default(),
                        operation.quantity.unwrap_or_default(),
                    )
                    && near(row.get(4)?, operation.amount)
                    && near(row.get(5)?, operation.fee)
                    && near(row.get(6)?, operation.tax))
            },
        )
        .optional()?;
    Ok(same)
}

/// What the operations of an account up to a moment leave of each instrument.
pub fn quantities_at(
    conn: &Connection,
    account: &str,
    at: i64,
) -> Result<Vec<(String, f64)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT isin, SUM(CASE kind WHEN 'BUY' THEN shares ELSE -shares END)
         FROM transactions
         WHERE account_id = ?1 AND ts <= ?2 AND kind IN ('BUY', 'SELL') AND isin IS NOT NULL
         GROUP BY isin",
    )?;
    let rows = statement
        .query_map(params![account, at], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Whether an operation or a position of the connection is on this instrument.
pub fn uses(conn: &Connection, connection: &str, isin: &str) -> Result<bool, AppError> {
    let used = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM transactions WHERE connection_id = ?1 AND isin = ?2)
             OR EXISTS(SELECT 1 FROM broker_positions WHERE connection_id = ?1 AND isin = ?2)",
        params![connection, isin],
        |row| row.get(0),
    )?;
    Ok(used)
}

/// When the positions kept for an account were true. An account may hold nothing, so this is
/// not read from its positions.
pub fn positions_date(conn: &Connection, account: &str) -> Result<Option<i64>, AppError> {
    let last = conn.query_row(
        "SELECT MAX(positions_at) FROM file_imports WHERE account_id = ?1",
        [account],
        |row| row.get(0),
    )?;
    Ok(last)
}

/// Remembers a file. The data of the connection are as old as the account read the longest ago.
pub fn record(conn: &Connection, file: &FileImport) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO file_imports(connection_id, account_id, period_from, period_to, positions_at,
                                  imported_at, fingerprint, added)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            file.connection,
            file.account,
            file.from,
            file.to,
            file.positions_at,
            file.imported_at,
            file.fingerprint,
            file.added as i64
        ],
    )?;
    // Noon, so that the day is the same in Paris.
    conn.execute(
        "UPDATE connections SET last_sync_at = ?2, data_as_of = (
           SELECT CAST(strftime('%s', MIN(last) || ' 12:00:00') AS INTEGER) FROM (
             SELECT MAX(period_to) AS last FROM file_imports
             WHERE connection_id = ?1 GROUP BY account_id))
         WHERE id = ?1",
        params![file.connection, file.imported_at],
    )?;
    Ok(())
}

/// Erases what was read from files for a connection, and the connection. Its watch list, its
/// targets and the ISINs confirmed stay, for the day it comes back (D10).
pub fn remove(conn: &mut Connection, connection: &str) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    insurance::forget(&tx, connection)?;
    let accounts: Vec<String> = tx
        .prepare("SELECT id FROM accounts WHERE connection_id = ?1")?
        .query_map([connection], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    for account in accounts {
        for table in ["transactions", "broker_positions", "file_imports"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE account_id = ?1"),
                [&account],
            )?;
        }
        tx.execute("DELETE FROM accounts WHERE id = ?1", [&account])?;
    }
    tx.execute("DELETE FROM connections WHERE id = ?1", [connection])?;
    tx.commit()?;
    Ok(())
}
