//! Every SQL query of the application, always with bound parameters.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::broker::account_id;
use crate::broker::catalogue;
use crate::broker::model::{AccountKind, BrokerAccount, BrokerOperation};
use crate::domain::classify::{Flow, Kind};
use crate::domain::costs::Charge;
use crate::domain::positions::Movement;
use crate::domain::tax::{Account, Op};
use crate::error::AppError;
use crate::market::candles::Candle;

const APP_ERRORS_KEPT: i64 = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct SourceRow {
    pub source: String,
    pub symbol: String,
    pub exch_code: Option<String>,
    pub label: String,
    pub currency: Option<String>,
    pub rank: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstrumentRow {
    pub isin: String,
    pub name: String,
    pub kind: String,
    pub tr_exchange: Option<String>,
    pub tr_symbol: Option<String>,
    pub pea_eligible: Option<bool>,
    /// When the instrument sheet was last read; 0 when it never was.
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRow {
    pub account_id: String,
    pub isin: String,
    pub account_kind: String,
    pub qty: f64,
}

pub fn account_upsert(
    conn: &Connection,
    id: &str,
    kind: &str,
    label: &str,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO accounts(id, kind, label, external_id) VALUES(?1, ?2, ?3, ?1)
         ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, label = excluded.label",
        params![id, kind, label],
    )?;
    Ok(())
}

/// Saves an account of a connection as the broker names it.
pub fn account_save(
    conn: &Connection,
    connection: &str,
    account: &BrokerAccount,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, label = excluded.label,
           family = excluded.family, currency = excluded.currency",
        params![
            account_id(connection, &account.external_id),
            account.kind.as_str(),
            account.label,
            connection,
            account.external_id,
            account.family.as_str(),
            account.currency
        ],
    )?;
    Ok(())
}

/// `(identifier at the broker, kind)` of the accounts of a connection.
pub fn accounts_of(conn: &Connection, connection: &str) -> Result<Vec<(String, String)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT COALESCE(external_id, id), kind FROM accounts WHERE connection_id = ?1
         ORDER BY kind, id",
    )?;
    let rows = statement
        .query_map(params![connection], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// `(id, kind)` of every account.
pub fn accounts(conn: &Connection) -> Result<Vec<(String, String)>, AppError> {
    let mut statement = conn.prepare("SELECT id, kind FROM accounts ORDER BY kind, id")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The connection of every account, by account identifier.
pub fn account_connections(conn: &Connection) -> Result<HashMap<String, String>, AppError> {
    let mut statement = conn.prepare("SELECT id, connection_id FROM accounts")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(rows)
}

/// The kind of each account, by connection: `(connection, kind)`.
pub fn account_kinds_by_connection(conn: &Connection) -> Result<Vec<(String, String)>, AppError> {
    let mut statement =
        conn.prepare("SELECT connection_id, kind FROM accounts ORDER BY connection_id, id")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The failures written since `since` (unix seconds), newest first.
pub fn app_errors_since(conn: &Connection, since: i64) -> Result<Vec<AppErrorRow>, AppError> {
    let mut statement = conn.prepare(
        "SELECT ts, source, topic, message FROM app_errors WHERE ts > ?1 ORDER BY id DESC",
    )?;
    let rows = statement
        .query_map(params![since], |row| {
            Ok(AppErrorRow {
                ts: row.get(0)?,
                source: row.get(1)?,
                topic: row.get(2)?,
                message: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Replaces the positions of the given accounts with `rows`: `(account_id, isin, qty)`.
pub fn positions_replace(
    conn: &mut Connection,
    account_ids: &[String],
    rows: &[(String, String, f64)],
    synced_at: i64,
) -> Result<(), AppError> {
    positions_replace_for(
        conn,
        catalogue::TRADE_REPUBLIC_CONNECTION,
        account_ids,
        rows,
        synced_at,
    )
}

/// Same, for a connection: the accounts are named as the broker names them.
pub fn positions_replace_for(
    conn: &mut Connection,
    connection: &str,
    external_ids: &[String],
    rows: &[(String, String, f64)],
    synced_at: i64,
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    positions_write(&tx, connection, external_ids, rows, synced_at)?;
    tx.commit()?;
    Ok(())
}

/// Same, inside the transaction of the caller.
pub fn positions_write(
    conn: &Connection,
    connection: &str,
    external_ids: &[String],
    rows: &[(String, String, f64)],
    synced_at: i64,
) -> Result<(), AppError> {
    for external_id in external_ids {
        conn.execute(
            "DELETE FROM broker_positions WHERE account_id = ?1",
            params![account_id(connection, external_id)],
        )?;
    }
    for (external_id, isin, qty) in rows {
        conn.execute(
            "INSERT OR REPLACE INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![account_id(connection, external_id), isin, qty, synced_at, connection],
        )?;
    }
    Ok(())
}

/// Whose accounts a read of the positions or of the operations takes (PLAN-11 D1). Every such
/// read asks for it: the figures of a broker never enter the pages of another by omission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    /// All the cash accounts, whatever the broker: for what belongs to none (an alert, a check).
    Every,
    /// The accounts of one connection (`connections.id`).
    Of(String),
}

impl Whose {
    pub fn of(connection: &str) -> Self {
        Whose::Of(connection.to_owned())
    }

    /// Bound in the queries, where NULL takes every connection.
    pub fn connection(&self) -> Option<&str> {
        match self {
            Whose::Every => None,
            Whose::Of(connection) => Some(connection),
        }
    }
}

/// The name of the broker a screen shows, as its texts say it.
pub fn broker_name(conn: &Connection, whose: &Whose) -> Result<String, AppError> {
    let Some(connection) = whose
        .connection()
        .filter(|connection| *connection != catalogue::TRADE_REPUBLIC_CONNECTION)
    else {
        return Ok("Trade Republic".to_owned());
    };
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT broker, label FROM connections WHERE id = ?1",
            [connection],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(found.map_or_else(
        || "ce courtier".to_owned(),
        |(broker, label)| catalogue::find(&broker).map_or(label, |entry| entry.name.to_owned()),
    ))
}

/// Positions currently held.
pub fn held(conn: &Connection, whose: &Whose) -> Result<Vec<HeldRow>, AppError> {
    let mut statement = conn.prepare(
        "SELECT p.isin, a.kind, p.qty, p.account_id FROM broker_positions p
         JOIN accounts a ON a.id = p.account_id
         LEFT JOIN instruments i ON i.isin = p.isin
         WHERE p.qty > 0 AND a.family = 'CASH' AND (?1 IS NULL OR a.connection_id = ?1)
         ORDER BY CASE a.kind WHEN 'PEA' THEN 0 WHEN 'CTO' THEN 1 ELSE 2 END,
                  i.name COLLATE NOCASE, p.isin",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            Ok(HeldRow {
                isin: row.get(0)?,
                account_kind: row.get(1)?,
                qty: row.get(2)?,
                account_id: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Adds an instrument seen in a portfolio, without overwriting a sheet already read.
pub fn instrument_seed(
    conn: &Connection,
    isin: &str,
    name: &str,
    kind: &str,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO instruments(isin, name, kind, updated_at) VALUES(?1, ?2, ?3, 0)
         ON CONFLICT(isin) DO UPDATE SET name = excluded.name, kind = excluded.kind
         WHERE instruments.updated_at = 0",
        params![isin, name, kind],
    )?;
    Ok(())
}

pub fn instrument_save(conn: &Connection, row: &InstrumentRow) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO instruments(isin, name, kind, tr_exchange, tr_symbol, pea_eligible, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(isin) DO UPDATE SET
           name = excluded.name, kind = excluded.kind, tr_exchange = excluded.tr_exchange,
           tr_symbol = excluded.tr_symbol, pea_eligible = excluded.pea_eligible,
           updated_at = excluded.updated_at",
        params![
            row.isin,
            row.name,
            row.kind,
            row.tr_exchange,
            row.tr_symbol,
            row.pea_eligible,
            row.updated_at
        ],
    )?;
    // A crypto-currency is named by its symbol: the alias is what finds its sheet again.
    if let (Some(symbol), "CRYPTO") = (row.tr_symbol.as_deref(), row.kind.as_str()) {
        if !symbol.is_empty() {
            conn.execute(
                "INSERT OR REPLACE INTO instrument_aliases(broker, code, isin) VALUES(?1, ?2, ?3)",
                params![catalogue::TRADE_REPUBLIC, symbol, row.isin],
            )?;
        }
    }
    Ok(())
}

/// `(isin, name, kind)` of every instrument the application knows, by name.
pub fn instrument_names(conn: &Connection) -> Result<Vec<(String, String, String)>, AppError> {
    let mut statement = conn
        .prepare("SELECT isin, name, kind FROM instruments ORDER BY name COLLATE NOCASE, isin")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn instrument_get(conn: &Connection, isin: &str) -> Result<Option<InstrumentRow>, AppError> {
    let row = conn
        .query_row(
            "SELECT isin, name, kind, tr_exchange, tr_symbol, pea_eligible, updated_at
             FROM instruments WHERE isin = ?1",
            params![isin],
            |row| {
                Ok(InstrumentRow {
                    isin: row.get(0)?,
                    name: row.get(1)?,
                    kind: row.get(2)?,
                    tr_exchange: row.get(3)?,
                    tr_symbol: row.get(4)?,
                    pea_eligible: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Saves the raw answer of a topic for the instrument sheet (§ 5).
pub fn document_save(
    conn: &Connection,
    isin: &str,
    topic: &str,
    json: &str,
    fetched_at: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR REPLACE INTO tr_documents(isin, topic, json, fetched_at) VALUES(?1, ?2, ?3, ?4)",
        params![isin, topic, json, fetched_at],
    )?;
    Ok(())
}

/// Saves the answer of a market service other than Trade Republic.
pub fn market_document_save(
    conn: &Connection,
    source: &str,
    symbol: &str,
    topic: &str,
    json: &str,
    fetched_at: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR REPLACE INTO market_documents(source, symbol, topic, json, fetched_at)
         VALUES(?1, ?2, ?3, ?4, ?5)",
        params![source, symbol, topic, json, fetched_at],
    )?;
    Ok(())
}

/// What Trade Republic told of a fund and when: kept under its ISIN.
pub fn fund_details(conn: &Connection, isin: &str) -> Result<Option<(String, i64)>, AppError> {
    let details = conn
        .query_row(
            "SELECT json, fetched_at FROM market_documents
             WHERE source = 'TR' AND symbol = ?1 AND topic = 'etfDetails'",
            params![isin],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(details)
}

/// The answer kept for an instrument: `(symbol, json, fetched_at)`, the most recent one
/// among its symbols of `source`.
pub fn market_document(
    conn: &Connection,
    isin: &str,
    source: &str,
    topic: &str,
) -> Result<Option<(String, String, i64)>, AppError> {
    let document = conn
        .query_row(
            "SELECT d.symbol, d.json, d.fetched_at FROM market_documents d
             JOIN chart_sources s ON s.source = d.source AND s.symbol = d.symbol
             WHERE s.isin = ?1 AND d.source = ?2 AND d.topic = ?3
             ORDER BY d.fetched_at DESC, s.rank LIMIT 1",
            params![isin, source, topic],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(document)
}

/// The raw answer of a topic and when it was read.
pub fn document_get(
    conn: &Connection,
    isin: &str,
    topic: &str,
) -> Result<Option<(String, i64)>, AppError> {
    let document = conn
        .query_row(
            "SELECT json, fetched_at FROM tr_documents WHERE isin = ?1 AND topic = ?2",
            params![isin, topic],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(document)
}

/// `(type, name)` of the tags of an instrument.
/// Saves the headlines of an instrument or of a market theme.
pub fn news_feed_save(
    conn: &Connection,
    key: &str,
    json: &str,
    fetched_at: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR REPLACE INTO news_feeds(key, json, fetched_at) VALUES(?1, ?2, ?3)",
        params![key, json, fetched_at],
    )?;
    Ok(())
}

/// The headlines kept under a key and when they were read.
pub fn news_feed_get(conn: &Connection, key: &str) -> Result<Option<(String, i64)>, AppError> {
    let feed = conn
        .query_row(
            "SELECT json, fetched_at FROM news_feeds WHERE key = ?1",
            params![key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(feed)
}

pub fn tags(conn: &Connection, isin: &str) -> Result<Vec<(String, String)>, AppError> {
    let mut statement = conn
        .prepare("SELECT type, name FROM instrument_tags WHERE isin = ?1 ORDER BY type, tag_id")?;
    let rows = statement
        .query_map(params![isin], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// An operation of the history of an instrument.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    pub account_kind: String,
    pub movement: Movement,
    /// Price of one share, when Trade Republic gives it.
    pub price: Option<f64>,
    pub fee: f64,
}

/// Buys, sales and dividends of one instrument, in date order, with the account kind.
/// Same amounts as `movements`.
pub fn history(conn: &Connection, whose: &Whose, isin: &str) -> Result<Vec<HistoryRow>, AppError> {
    let mut statement = conn.prepare(
        "SELECT a.kind, t.ts,
                CASE WHEN t.flow = 'SHARES_IN' THEN 'BUY' ELSE t.kind END,
                t.shares,
                CASE WHEN t.flow = 'SHARES_IN' THEN t.shares * COALESCE(
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin AND c.day <= date(t.ts, 'unixepoch')
                      ORDER BY c.day DESC LIMIT 1),
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin ORDER BY c.day LIMIT 1),
                    0)
                ELSE t.amount END,
                t.price, t.fee
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.isin = ?1 AND a.family = 'CASH' AND (?2 IS NULL OR a.connection_id = ?2)
           AND (t.kind IN ('BUY', 'SELL', 'DIVIDEND') OR t.flow = 'SHARES_IN')
         ORDER BY t.ts, t.id",
    )?;
    let rows = statement
        .query_map(params![isin, whose.connection()], |row| {
            let kind: String = row.get(2)?;
            Ok(HistoryRow {
                account_kind: row.get(0)?,
                movement: Movement {
                    ts: row.get(1)?,
                    kind: match kind.as_str() {
                        "BUY" => Kind::Buy,
                        "SELL" => Kind::Sell,
                        _ => Kind::Dividend,
                    },
                    shares: row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                    amount: row.get(4)?,
                },
                price: row.get(5)?,
                fee: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Replaces the tags of an instrument: `(type, id, name)`.
pub fn tags_replace(
    conn: &mut Connection,
    isin: &str,
    tags: &[(String, String, String)],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM instrument_tags WHERE isin = ?1", params![isin])?;
    for (kind, id, name) in tags {
        tx.execute(
            "INSERT OR REPLACE INTO instrument_tags(isin, type, tag_id, name)
             VALUES(?1, ?2, ?3, ?4)",
            params![isin, kind, id, name],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Identifiers of the tags of a type, the one `tag_name` names first.
pub fn tag_ids(conn: &Connection, isin: &str, kind: &str) -> Result<Vec<String>, AppError> {
    let mut statement = conn.prepare(
        "SELECT tag_id FROM instrument_tags WHERE isin = ?1 AND type = ?2 ORDER BY tag_id",
    )?;
    let ids = statement
        .query_map(params![isin, kind], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids)
}

/// Name of the first tag of a type (`sector`, `country`...), when there is one.
pub fn tag_name(conn: &Connection, isin: &str, kind: &str) -> Result<Option<String>, AppError> {
    let name = conn
        .query_row(
            "SELECT name FROM instrument_tags WHERE isin = ?1 AND type = ?2
             ORDER BY tag_id LIMIT 1",
            params![isin, kind],
            |row| row.get(0),
        )
        .optional()?;
    Ok(name)
}

/// The sheet of an instrument a broker names by its own code (a crypto-currency by its symbol).
pub fn isin_by_alias(
    conn: &Connection,
    broker: &str,
    code: &str,
) -> Result<Option<String>, AppError> {
    let isin = conn
        .query_row(
            "SELECT isin FROM instrument_aliases WHERE broker = ?1 AND code = ?2",
            params![broker, code],
            |row| row.get(0),
        )
        .optional()?;
    Ok(isin)
}

/// Remembers the instrument a broker names by `code`.
pub fn alias_save(conn: &Connection, broker: &str, code: &str, isin: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR REPLACE INTO instrument_aliases(broker, code, isin) VALUES(?1, ?2, ?3)",
        params![broker, code, isin],
    )?;
    Ok(())
}

/// `(isin, name, exchange of OpenFIGI, symbol of Yahoo)` of every exchange of every instrument.
pub fn listed_instruments(
    conn: &Connection,
) -> Result<Vec<(String, String, String, String)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT i.isin, i.name, s.exch_code, s.symbol
         FROM chart_sources s JOIN instruments i ON i.isin = s.isin
         WHERE s.source = 'YAHOO' AND s.exch_code IS NOT NULL
         ORDER BY i.isin, s.rank",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Replaces the watch list, keeping the order given.
pub fn watchlist_replace(conn: &mut Connection, isins: &[String]) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM watchlist", [])?;
    for (position, isin) in (0i64..).zip(isins) {
        tx.execute(
            "INSERT OR IGNORE INTO watchlist(isin, position) VALUES(?1, ?2)",
            params![isin, position],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn watchlist(conn: &Connection) -> Result<Vec<String>, AppError> {
    strings(conn, "SELECT isin FROM watchlist ORDER BY position", [])
}

/// Whether what `whose` watches is the list kept by the broker itself, rather than by Vigie.
pub fn list_of_broker(whose: &Whose) -> bool {
    whose.connection() == Some(catalogue::TRADE_REPUBLIC_CONNECTION)
}

/// What is watched in the space of a connection; for all of them, each instrument once.
pub fn watched(conn: &Connection, whose: &Whose) -> Result<Vec<String>, AppError> {
    let local = |connection: Option<&str>| {
        strings(
            conn,
            "SELECT isin FROM local_watchlist WHERE ?1 IS NULL OR connection_id = ?1
             ORDER BY connection_id, position",
            params![connection],
        )
    };
    match whose {
        Whose::Of(_) if list_of_broker(whose) => watchlist(conn),
        Whose::Of(connection) => local(Some(connection)),
        Whose::Every => {
            let mut all = watchlist(conn)?;
            for isin in local(None)? {
                if !all.contains(&isin) {
                    all.push(isin);
                }
            }
            Ok(all)
        }
    }
}

/// Adds an instrument at the end of the list Vigie keeps for a connection.
pub fn local_watch_add(conn: &Connection, whose: &Whose, isin: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR IGNORE INTO local_watchlist(connection_id, isin, position)
         SELECT id, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM local_watchlist
                         WHERE connection_id = ?1)
         FROM connections WHERE id = ?1",
        params![whose.connection(), isin],
    )?;
    Ok(())
}

pub fn local_watch_remove(conn: &Connection, whose: &Whose, isin: &str) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM local_watchlist WHERE connection_id = ?1 AND isin = ?2",
        params![whose.connection(), isin],
    )?;
    Ok(())
}

/// Instruments held or watched.
pub fn tracked_isins(conn: &Connection) -> Result<Vec<String>, AppError> {
    strings(
        conn,
        "SELECT isin FROM broker_positions WHERE qty > 0
         UNION SELECT isin FROM watchlist
         UNION SELECT isin FROM local_watchlist ORDER BY 1",
        [],
    )
}

/// Instruments held now, or bought or sold since `since` (unix seconds), at one connection or,
/// without one, at any.
pub fn isins_held_since(
    conn: &Connection,
    connection: Option<&str>,
    since: i64,
) -> Result<Vec<String>, AppError> {
    strings(
        conn,
        "SELECT isin FROM broker_positions
               WHERE qty > 0 AND (?1 IS NULL OR connection_id = ?1)
         UNION SELECT isin FROM transactions
               WHERE isin IS NOT NULL AND (kind IN ('BUY', 'SELL') OR flow = 'SHARES_IN')
                 AND (?1 IS NULL OR connection_id = ?1) AND ts >= ?2
         ORDER BY 1",
        params![connection, since],
    )
}

pub fn last_transaction_ts(conn: &Connection, connection: &str) -> Result<Option<i64>, AppError> {
    let ts = conn.query_row(
        "SELECT MAX(ts) FROM transactions WHERE connection_id = ?1",
        params![connection],
        |row| row.get(0),
    )?;
    Ok(ts)
}

/// Inserts or replaces by identifier.
pub fn transactions_upsert(
    conn: &mut Connection,
    operations: &[BrokerOperation],
) -> Result<(), AppError> {
    transactions_upsert_for(conn, catalogue::TRADE_REPUBLIC_CONNECTION, operations)
}

/// Same, for a connection: the accounts of the operations are named as the broker names them.
pub fn transactions_upsert_for(
    conn: &mut Connection,
    connection: &str,
    operations: &[BrokerOperation],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    for operation in operations {
        transaction_save(&tx, connection, operation)?;
    }
    tx.commit()?;
    Ok(())
}

/// Inserts or replaces one operation, inside the transaction of the caller.
pub fn transaction_save(
    conn: &Connection,
    connection: &str,
    operation: &BrokerOperation,
) -> Result<(), AppError> {
    conn.execute(
            "INSERT OR REPLACE INTO transactions
             (id, account_id, ts, kind, broker_type, flow, isin, shares, price, amount, fee, tax, raw,
              connection_id)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                operation.id,
                account_id(connection, &operation.account),
                operation.ts,
                operation.kind.as_str(),
                operation.broker_type,
                operation.flow.as_str(),
                operation.instrument.as_ref().and_then(|i| i.isin.as_deref()),
                operation.quantity,
                operation.price,
                operation.amount,
                operation.fee,
                operation.tax,
                operation.raw,
                connection
            ],
        )?;
    Ok(())
}

/// Saves daily closes: `(day, close)` with days as `YYYY-MM-DD`.
pub fn closes_upsert(
    conn: &mut Connection,
    isin: &str,
    closes: &[(String, f64)],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    for (day, close) in closes {
        tx.execute(
            "INSERT OR REPLACE INTO tr_daily_close(isin, day, close) VALUES(?1, ?2, ?3)",
            params![isin, day, close],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Label of the preferred exchange that has a chart.
/// Every instrument known, to search among them: `(isin, name, symbol)`. The symbol is the one
/// of the broker, which is how a crypto-currency is named.
pub fn instruments_to_search(
    conn: &Connection,
) -> Result<Vec<(String, String, Option<String>)>, AppError> {
    let mut statement = conn.prepare("SELECT isin, name, tr_symbol FROM instruments")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn main_source_label(conn: &Connection, isin: &str) -> Result<Option<String>, AppError> {
    let label = conn
        .query_row(
            "SELECT label FROM chart_sources WHERE isin = ?1 ORDER BY rank LIMIT 1",
            params![isin],
            |row| row.get(0),
        )
        .optional()?;
    Ok(label)
}

pub fn sources(conn: &Connection, isin: &str) -> Result<Vec<SourceRow>, AppError> {
    let mut statement = conn.prepare(
        "SELECT source, symbol, exch_code, label, currency, rank
         FROM chart_sources WHERE isin = ?1 ORDER BY rank",
    )?;
    let rows = statement
        .query_map(params![isin], |row| {
            Ok(SourceRow {
                source: row.get(0)?,
                symbol: row.get(1)?,
                exch_code: row.get(2)?,
                label: row.get(3)?,
                currency: row.get(4)?,
                rank: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn sources_replace(
    conn: &mut Connection,
    isin: &str,
    sources: &[SourceRow],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM chart_sources WHERE isin = ?1", params![isin])?;
    for source in sources {
        tx.execute(
            "INSERT OR IGNORE INTO chart_sources
             (isin, source, symbol, exch_code, label, currency, rank)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                isin,
                source.source,
                source.symbol,
                source.exch_code,
                source.label,
                source.currency,
                source.rank
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn source_currency_set(
    conn: &Connection,
    source: &str,
    symbol: &str,
    currency: &str,
) -> Result<(), AppError> {
    conn.execute(
        "UPDATE chart_sources SET currency = ?3 WHERE source = ?1 AND symbol = ?2",
        params![source, symbol, currency],
    )?;
    Ok(())
}

/// Currency of the prices of a series, when known.
pub fn source_currency(
    conn: &Connection,
    source: &str,
    symbol: &str,
) -> Result<Option<String>, AppError> {
    let currency = conn
        .query_row(
            "SELECT currency FROM chart_sources
             WHERE source = ?1 AND symbol = ?2 AND currency IS NOT NULL",
            params![source, symbol],
            |row| row.get(0),
        )
        .optional()?;
    Ok(currency)
}

/// Buys, sales and dividends in date order: `(account_id, isin, movement)`.
///
/// Shares received without a payment count as bought at the Trade Republic close of
/// that day, else at the oldest close known.
pub fn movements(
    conn: &Connection,
    whose: &Whose,
) -> Result<Vec<(String, String, Movement)>, AppError> {
    // The flow is tested too: such lines may have been saved before they counted.
    let mut statement = conn.prepare(
        "SELECT t.account_id, t.isin, t.ts,
                CASE WHEN t.flow = 'SHARES_IN' THEN 'BUY' ELSE t.kind END,
                t.shares,
                CASE WHEN t.flow = 'SHARES_IN' THEN t.shares * COALESCE(
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin AND c.day <= date(t.ts, 'unixepoch')
                      ORDER BY c.day DESC LIMIT 1),
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin ORDER BY c.day LIMIT 1),
                    0)
                ELSE t.amount END
         FROM transactions t
         WHERE t.isin IS NOT NULL
           AND t.account_id IN (SELECT id FROM accounts WHERE family = 'CASH'
                                  AND (?1 IS NULL OR connection_id = ?1))
           AND (t.kind IN ('BUY', 'SELL', 'DIVIDEND') OR t.flow = 'SHARES_IN')
         ORDER BY t.ts, t.id",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            let kind: String = row.get(3)?;
            Ok((
                row.get(0)?,
                row.get(1)?,
                Movement {
                    ts: row.get(2)?,
                    kind: match kind.as_str() {
                        "BUY" => Kind::Buy,
                        "SELL" => Kind::Sell,
                        _ => Kind::Dividend,
                    },
                    shares: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                    amount: row.get(5)?,
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Daily Trade Republic closes of an instrument, by day.
pub fn closes(conn: &Connection, isin: &str) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
    let mut statement = conn.prepare("SELECT day, close FROM tr_daily_close WHERE isin = ?1")?;
    let rows = statement
        .query_map(params![isin], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, close)| Some((day.parse().ok()?, close)))
        .collect())
}

/// `(source, symbol)` chosen by the user.
pub fn chart_choice(conn: &Connection, isin: &str) -> Result<Option<(String, String)>, AppError> {
    let choice = conn
        .query_row(
            "SELECT source, symbol FROM chart_choice WHERE isin = ?1",
            params![isin],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(choice)
}

pub fn chart_choice_set(
    conn: &Connection,
    isin: &str,
    source: &str,
    symbol: &str,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO chart_choice(isin, source, symbol) VALUES(?1, ?2, ?3)
         ON CONFLICT(isin) DO UPDATE SET source = excluded.source, symbol = excluded.symbol",
        params![isin, source, symbol],
    )?;
    Ok(())
}

pub fn chart_choice_remove(conn: &Connection, isin: &str) -> Result<(), AppError> {
    conn.execute("DELETE FROM chart_choice WHERE isin = ?1", params![isin])?;
    Ok(())
}

/// Candles of one series, oldest first.
pub fn candles(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
) -> Result<Vec<Candle>, AppError> {
    let mut statement = conn.prepare(
        "SELECT ts, o, h, l, c, v FROM candles
         WHERE source = ?1 AND symbol = ?2 AND interval = ?3 ORDER BY ts",
    )?;
    let rows = statement
        .query_map(params![source, symbol, interval], |row| {
            Ok(Candle {
                t: row.get(0)?,
                o: row.get(1)?,
                h: row.get(2)?,
                l: row.get(3)?,
                c: row.get(4)?,
                v: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// `(opening time, close)` of the candles of one series from `from`, oldest first.
pub fn candle_closes(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
    from: i64,
) -> Result<Vec<(i64, f64)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT ts, c FROM candles
         WHERE source = ?1 AND symbol = ?2 AND interval = ?3 AND ts >= ?4 ORDER BY ts",
    )?;
    let rows = statement
        .query_map(params![source, symbol, interval, from], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn candle_last_ts(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
) -> Result<Option<i64>, AppError> {
    let ts = conn.query_row(
        "SELECT MAX(ts) FROM candles WHERE source = ?1 AND symbol = ?2 AND interval = ?3",
        params![source, symbol, interval],
        |row| row.get(0),
    )?;
    Ok(ts)
}

pub fn candle_fetched_at(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
) -> Result<Option<i64>, AppError> {
    let at = conn
        .query_row(
            "SELECT fetched_at FROM candle_fetch
             WHERE source = ?1 AND symbol = ?2 AND interval = ?3",
            params![source, symbol, interval],
            |row| row.get(0),
        )
        .optional()?;
    Ok(at)
}

/// Replaces the cached candles from `from` onwards, drops those older than
/// `prune_before` and notes the time of the request.
#[allow(clippy::too_many_arguments)]
pub fn candles_store(
    conn: &mut Connection,
    source: &str,
    symbol: &str,
    interval: &str,
    from: Option<i64>,
    candles: &[Candle],
    prune_before: Option<i64>,
    fetched_at: i64,
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    if let Some(from) = from {
        tx.execute(
            "DELETE FROM candles
             WHERE source = ?1 AND symbol = ?2 AND interval = ?3 AND ts >= ?4",
            params![source, symbol, interval, from],
        )?;
    }
    {
        let mut insert = tx.prepare(
            "INSERT OR REPLACE INTO candles(source, symbol, interval, ts, o, h, l, c, v)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        for c in candles {
            insert.execute(params![
                source, symbol, interval, c.t, c.o, c.h, c.l, c.c, c.v
            ])?;
        }
    }
    if let Some(before) = prune_before {
        tx.execute(
            "DELETE FROM candles
             WHERE source = ?1 AND symbol = ?2 AND interval = ?3 AND ts < ?4",
            params![source, symbol, interval, before],
        )?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO candle_fetch(source, symbol, interval, fetched_at)
         VALUES(?1, ?2, ?3, ?4)",
        params![source, symbol, interval, fetched_at],
    )?;
    tx.commit()?;
    Ok(())
}

/// An alert as kept; `params` is JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertRow {
    pub id: i64,
    /// `None` for the alert of the whole portfolio.
    pub isin: Option<String>,
    pub kind: String,
    pub params: String,
    pub rearm: bool,
    pub armed: bool,
    pub created_at: i64,
    pub last_triggered_at: Option<i64>,
}

const ALERT_COLUMNS: &str = "id, isin, kind, params, rearm, armed, created_at, last_triggered_at";

fn alert_rows(
    conn: &Connection,
    filter: &str,
    parameters: impl rusqlite::Params,
) -> Result<Vec<AlertRow>, AppError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {ALERT_COLUMNS} FROM alerts {filter} ORDER BY isin, id"
    ))?;
    let rows = statement
        .query_map(parameters, |row| {
            Ok(AlertRow {
                id: row.get(0)?,
                isin: row.get(1)?,
                kind: row.get(2)?,
                params: row.get(3)?,
                rearm: row.get(4)?,
                armed: row.get(5)?,
                created_at: row.get(6)?,
                last_triggered_at: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn alerts_all(conn: &Connection) -> Result<Vec<AlertRow>, AppError> {
    alert_rows(conn, "", [])
}

/// The alerts of an instrument, or those of the portfolio.
pub fn alerts_of(conn: &Connection, isin: Option<&str>) -> Result<Vec<AlertRow>, AppError> {
    alert_rows(conn, "WHERE isin IS ?1", params![isin])
}

/// Instruments with an alert that may still trigger, now or after waiting.
pub fn alert_isins(conn: &Connection) -> Result<Vec<String>, AppError> {
    strings(
        conn,
        "SELECT DISTINCT isin FROM alerts
         WHERE (armed = 1 OR rearm = 1) AND isin IS NOT NULL ORDER BY isin",
        [],
    )
}

pub fn alert_insert(
    conn: &Connection,
    isin: Option<&str>,
    kind: &str,
    params: &str,
    rearm: bool,
    created_at: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO alerts(isin, kind, params, rearm, armed, created_at)
         VALUES(?1, ?2, ?3, ?4, 1, ?5)",
        params![isin, kind, params, rearm, created_at],
    )?;
    Ok(())
}

pub fn alert_set(
    conn: &Connection,
    id: i64,
    armed: bool,
    last_triggered_at: Option<i64>,
) -> Result<(), AppError> {
    conn.execute(
        "UPDATE alerts SET armed = ?2, last_triggered_at = ?3 WHERE id = ?1",
        params![id, armed, last_triggered_at],
    )?;
    Ok(())
}

pub fn alert_delete(conn: &Connection, id: i64) -> Result<(), AppError> {
    conn.execute("DELETE FROM alerts WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn alert_delete_portfolio(conn: &Connection) -> Result<(), AppError> {
    conn.execute("DELETE FROM alerts WHERE kind = 'PORTFOLIO_DAY'", [])?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlertLogRow {
    pub alert_id: i64,
    pub ts: i64,
    pub isin: Option<String>,
    pub message: String,
}

pub fn alert_log_insert(
    conn: &Connection,
    alert_id: i64,
    ts: i64,
    isin: Option<&str>,
    message: &str,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO alert_log(alert_id, ts, isin, message) VALUES(?1, ?2, ?3, ?4)",
        params![alert_id, ts, isin, message],
    )?;
    Ok(())
}

/// The latest triggers, the newest first.
pub fn alert_log_recent(conn: &Connection, limit: u32) -> Result<Vec<AlertLogRow>, AppError> {
    let mut statement = conn.prepare(
        "SELECT alert_id, ts, isin, message FROM alert_log ORDER BY ts DESC, id DESC LIMIT ?1",
    )?;
    let rows = statement
        .query_map(params![limit], |row| {
            Ok(AlertLogRow {
                alert_id: row.get(0)?,
                ts: row.get(1)?,
                isin: row.get(2)?,
                message: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Highest and lowest of the candles from `from` up to `before`, if there are any.
pub fn candle_extremes(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
    from: i64,
    before: i64,
) -> Result<Option<(f64, f64)>, AppError> {
    let (high, low): (Option<f64>, Option<f64>) = conn.query_row(
        "SELECT MAX(h), MIN(l) FROM candles
         WHERE source = ?1 AND symbol = ?2 AND interval = ?3 AND ts >= ?4 AND ts < ?5",
        params![source, symbol, interval, from, before],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(high.zip(low))
}

/// Time and close of the last candle before `before`.
pub fn candle_before(
    conn: &Connection,
    source: &str,
    symbol: &str,
    interval: &str,
    before: i64,
) -> Result<Option<(i64, f64)>, AppError> {
    let found = conn
        .query_row(
            "SELECT ts, c FROM candles
             WHERE source = ?1 AND symbol = ?2 AND interval = ?3 AND ts < ?4
             ORDER BY ts DESC LIMIT 1",
            params![source, symbol, interval, before],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(found)
}

fn strings(
    conn: &Connection,
    sql: &str,
    parameters: impl rusqlite::Params,
) -> Result<Vec<String>, AppError> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement
        .query_map(parameters, |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppErrorRow {
    pub ts: i64,
    pub source: String,
    pub topic: String,
    pub message: String,
}

pub fn setting_get(conn: &Connection, key: &str) -> Result<Option<String>, AppError> {
    let value = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value)
}

pub fn setting_set(conn: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn app_error_insert(
    conn: &mut Connection,
    ts: i64,
    source: &str,
    topic: &str,
    message: &str,
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO app_errors(ts, source, topic, message) VALUES(?1, ?2, ?3, ?4)",
        params![ts, source, topic, message],
    )?;
    tx.execute(
        "DELETE FROM app_errors WHERE id NOT IN
         (SELECT id FROM app_errors ORDER BY id DESC LIMIT ?1)",
        params![APP_ERRORS_KEPT],
    )?;
    tx.commit()?;
    Ok(())
}

/// Newest first.
pub fn app_errors_recent(conn: &Connection, limit: u32) -> Result<Vec<AppErrorRow>, AppError> {
    let mut statement = conn
        .prepare("SELECT ts, source, topic, message FROM app_errors ORDER BY id DESC LIMIT ?1")?;
    let rows = statement
        .query_map(params![limit], |row| {
            Ok(AppErrorRow {
                ts: row.get(0)?,
                source: row.get(1)?,
                topic: row.get(2)?,
                message: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---- Claude (§ 5) ----

/// What one request to Claude used, written once the request is over.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageRow {
    pub ts: i64,
    pub feature: String,
    pub model: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub web_searches: i64,
    pub cost_usd: Option<f64>,
}

pub fn ai_usage_insert(conn: &Connection, row: &UsageRow) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO ai_usage(ts, feature, model, input_tokens, output_tokens, web_searches, cost_usd)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            row.ts,
            row.feature,
            row.model,
            row.input_tokens,
            row.output_tokens,
            row.web_searches,
            row.cost_usd
        ],
    )?;
    Ok(())
}

/// Estimated cost and number of requests since `since` (unix seconds).
pub fn ai_usage_since(conn: &Connection, since: i64) -> Result<(f64, i64), AppError> {
    let totals = conn.query_row(
        "SELECT COALESCE(SUM(cost_usd), 0), COUNT(*) FROM ai_usage WHERE ts >= ?1",
        params![since],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(totals)
}

/// An analysis of an instrument or a brief of the day, as kept in `ai_analyses`.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisRow {
    pub id: i64,
    pub kind: String,
    pub isin: Option<String>,
    pub created_at: i64,
    pub model: String,
    pub text: String,
    /// JSON array of `{title, url}`.
    pub sources: String,
    pub truncated: bool,
}

/// What an analysis is saved with.
pub struct NewAnalysis<'a> {
    /// The connection whose position was told to Claude.
    pub connection: &'a str,
    pub kind: &'a str,
    pub isin: Option<&'a str>,
    /// Paris day, `YYYY-MM-DD`.
    pub day: &'a str,
    pub model: &'a str,
    pub text: &'a str,
    pub sources: &'a str,
    pub truncated: bool,
}

/// Saves an analysis and what its request used, in one transaction. The two share one
/// time, which is how `ai_usage_of` finds the usage of an analysis again; the time is moved
/// on by a second while another request of the same kind already has it.
pub fn ai_analysis_save(
    conn: &mut Connection,
    analysis: &NewAnalysis<'_>,
    now: i64,
    usage: Option<&UsageRow>,
) -> Result<AnalysisRow, AppError> {
    let feature = if analysis.kind == "BRIEF" {
        "BRIEF"
    } else {
        "INSTRUMENT"
    };
    let tx = conn.transaction()?;
    let mut ts = now;
    while tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM ai_usage WHERE feature = ?1 AND ts = ?2)",
        params![feature, ts],
        |row| row.get::<_, bool>(0),
    )? {
        ts += 1;
    }
    tx.execute(
        "INSERT INTO ai_analyses(kind, isin, day, created_at, model, text, sources, truncated,
                                 connection_id)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            analysis.kind,
            analysis.isin,
            analysis.day,
            ts,
            analysis.model,
            analysis.text,
            analysis.sources,
            analysis.truncated,
            analysis.connection
        ],
    )?;
    let id = tx.last_insert_rowid();
    if let Some(usage) = usage {
        ai_usage_insert(
            &tx,
            &UsageRow {
                ts,
                feature: feature.to_owned(),
                ..usage.clone()
            },
        )?;
    }
    tx.commit()?;
    Ok(AnalysisRow {
        id,
        kind: analysis.kind.to_owned(),
        isin: analysis.isin.map(str::to_owned),
        created_at: ts,
        model: analysis.model.to_owned(),
        text: analysis.text.to_owned(),
        sources: analysis.sources.to_owned(),
        truncated: analysis.truncated,
    })
}

fn analysis_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AnalysisRow> {
    Ok(AnalysisRow {
        id: row.get(0)?,
        kind: row.get(1)?,
        isin: row.get(2)?,
        created_at: row.get(3)?,
        model: row.get(4)?,
        text: row.get(5)?,
        sources: row.get(6)?,
        truncated: row.get(7)?,
    })
}

const ANALYSIS_COLUMNS: &str = "id, kind, isin, created_at, model, text, sources, truncated";

pub fn ai_analysis_get(conn: &Connection, id: i64) -> Result<Option<AnalysisRow>, AppError> {
    let row = conn
        .query_row(
            &format!("SELECT {ANALYSIS_COLUMNS} FROM ai_analyses WHERE id = ?1"),
            params![id],
            analysis_row,
        )
        .optional()?;
    Ok(row)
}

/// `(id, created_at, model)` of the analyses of an instrument, most recent first. An analysis
/// tells the position of the broker it was asked for: it stays in the space of this broker.
pub fn ai_analyses_list(
    conn: &Connection,
    whose: &Whose,
    isin: &str,
) -> Result<Vec<(i64, i64, String)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, created_at, model FROM ai_analyses
         WHERE kind = 'INSTRUMENT' AND isin = ?1 AND (?2 IS NULL OR connection_id = ?2)
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = statement
        .query_map(params![isin, whose.connection()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The last brief written for a Paris day.
pub fn ai_brief_of_day(
    conn: &Connection,
    whose: &Whose,
    day: &str,
) -> Result<Option<AnalysisRow>, AppError> {
    let row = conn
        .query_row(
            &format!(
                "SELECT {ANALYSIS_COLUMNS} FROM ai_analyses
                 WHERE kind = 'BRIEF' AND day = ?1 AND (?2 IS NULL OR connection_id = ?2)
                 ORDER BY created_at DESC, id DESC LIMIT 1"
            ),
            params![day, whose.connection()],
            analysis_row,
        )
        .optional()?;
    Ok(row)
}

/// The usage written with an analysis (see `ai_analysis_save`).
pub fn ai_usage_of(
    conn: &Connection,
    analysis: &AnalysisRow,
) -> Result<Option<UsageRow>, AppError> {
    let feature = if analysis.kind == "BRIEF" {
        "BRIEF"
    } else {
        "INSTRUMENT"
    };
    let row = conn
        .query_row(
            "SELECT ts, feature, model, input_tokens, output_tokens, web_searches, cost_usd
             FROM ai_usage WHERE feature = ?1 AND ts = ?2",
            params![feature, analysis.created_at],
            |row| {
                Ok(UsageRow {
                    ts: row.get(0)?,
                    feature: row.get(1)?,
                    model: row.get(2)?,
                    input_tokens: row.get(3)?,
                    output_tokens: row.get(4)?,
                    web_searches: row.get(5)?,
                    cost_usd: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

// ---- Operations read by the assistant (§ 7.9) ----

/// What the assistant may ask about the operations. A text of `ALL` takes everything.
#[derive(Debug, Clone, Default)]
pub struct TransactionFilter {
    pub isin: Option<String>,
    /// Unix seconds, included.
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// `ALL`, `BUY`, `SELL`, `DIVIDEND` or `INTEREST`.
    pub kind: String,
}

/// An operation without the number of its account.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolTransaction {
    pub ts: i64,
    pub account_kind: String,
    /// `BUY`, `SELL`, `DIVIDEND` or `INTEREST`.
    pub kind: String,
    pub name: Option<String>,
    pub isin: Option<String>,
    pub shares: Option<f64>,
    pub amount: f64,
    pub fee: f64,
    pub tax: f64,
}

/// The most recent operations first, at most `limit`.
pub fn transactions_filtered(
    conn: &Connection,
    whose: &Whose,
    filter: &TransactionFilter,
    limit: u32,
) -> Result<Vec<ToolTransaction>, AppError> {
    // Only fixed pieces of SQL are written here; the values are bound.
    let kind_clause = match filter.kind.as_str() {
        "BUY" => "t.kind = 'BUY'",
        "SELL" => "t.kind = 'SELL'",
        "DIVIDEND" => "t.kind = 'DIVIDEND'",
        "INTEREST" => "t.flow = 'INTEREST'",
        _ => "(t.kind IN ('BUY', 'SELL', 'DIVIDEND') OR t.flow = 'INTEREST')",
    };
    let mut sql = format!(
        "SELECT t.ts, a.kind, t.kind, t.flow, i.name, t.isin, t.shares, t.amount, t.fee, t.tax
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN instruments i ON i.isin = t.isin
         WHERE a.family = 'CASH' AND {kind_clause}"
    );
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(connection) = whose.connection() {
        values.push(Box::new(connection.to_owned()));
        sql.push_str(&format!(" AND a.connection_id = ?{}", values.len()));
    }
    if let Some(isin) = &filter.isin {
        values.push(Box::new(isin.clone()));
        sql.push_str(&format!(" AND t.isin = ?{}", values.len()));
    }
    if let Some(from) = filter.from {
        values.push(Box::new(from));
        sql.push_str(&format!(" AND t.ts >= ?{}", values.len()));
    }
    if let Some(to) = filter.to {
        values.push(Box::new(to));
        sql.push_str(&format!(" AND t.ts <= ?{}", values.len()));
    }
    values.push(Box::new(limit));
    sql.push_str(&format!(
        " ORDER BY t.ts DESC, t.id DESC LIMIT ?{}",
        values.len()
    ));
    let mut statement = conn.prepare(&sql)?;
    let rows = statement
        .query_map(rusqlite::params_from_iter(values.iter()), |row| {
            let kind: String = row.get(2)?;
            let flow: String = row.get(3)?;
            Ok(ToolTransaction {
                ts: row.get(0)?,
                account_kind: row.get(1)?,
                kind: if flow == Flow::Interest.as_str() {
                    "INTEREST".to_owned()
                } else {
                    kind
                },
                name: row.get(4)?,
                isin: row.get(5)?,
                shares: row.get(6)?,
                amount: row.get(7)?,
                fee: row.get(8)?,
                tax: row.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The fee of every operation and the tax withheld on dividends and interests, with the kind
/// of their account.
pub fn charges(conn: &Connection, whose: &Whose) -> Result<Vec<(String, Charge)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT a.kind, t.ts, t.fee,
                CASE WHEN t.kind = 'DIVIDEND' OR t.flow = 'INTEREST'
                     THEN t.tax ELSE 0 END
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE a.family = 'CASH'
           AND (?1 IS NULL OR a.connection_id = ?1)",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            Ok((
                row.get(0)?,
                Charge {
                    ts: row.get(1)?,
                    fee: row.get(2)?,
                    withheld: row.get(3)?,
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// `(kind of account, isin, ts)` of the shares received without a payment.
pub fn gifts(conn: &Connection, whose: &Whose) -> Result<Vec<(String, String, i64)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT a.kind, t.isin, t.ts
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.flow = 'SHARES_IN' AND t.isin IS NOT NULL AND a.family = 'CASH'
           AND (?1 IS NULL OR a.connection_id = ?1)",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Taxes withheld from sales and dividends: account kind, instrument, time and amount.
pub fn withheld(
    conn: &Connection,
    whose: &Whose,
) -> Result<Vec<(String, String, i64, f64)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT a.kind, t.isin, t.ts, t.tax
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.kind IN ('SELL', 'DIVIDEND') AND t.tax <> 0 AND t.isin IS NOT NULL
           AND a.family = 'CASH'
           AND (?1 IS NULL OR a.connection_id = ?1)",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---- Operations read by the tax estimate (§ 6.2) ----

/// Every operation in date order, cash movements included. Shares received without a payment
/// count as bought, valued as in `movements`.
pub fn tax_operations(conn: &Connection, whose: &Whose) -> Result<Vec<Op>, AppError> {
    let mut statement = conn.prepare(
        "SELECT t.ts, a.kind, t.isin, COALESCE(i.name, t.isin, ''),
                CASE WHEN t.flow = 'SHARES_IN' THEN 'BUY' ELSE t.kind END,
                t.flow, t.shares,
                CASE WHEN t.flow = 'SHARES_IN' THEN t.shares * COALESCE(
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin AND c.day <= date(t.ts, 'unixepoch')
                      ORDER BY c.day DESC LIMIT 1),
                    (SELECT c.close FROM tr_daily_close c
                      WHERE c.isin = t.isin ORDER BY c.day LIMIT 1),
                    0)
                ELSE t.amount END,
                t.tax, t.fee
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN instruments i ON i.isin = t.isin
         WHERE t.account_id IN (SELECT id FROM accounts WHERE family = 'CASH'
                                  AND (?1 IS NULL OR connection_id = ?1))
         ORDER BY t.ts, t.id",
    )?;
    let rows = statement
        .query_map(params![whose.connection()], |row| {
            let kind: String = row.get(4)?;
            let account: String = row.get(1)?;
            let flow: String = row.get(5)?;
            let unknown = |what: &str, value: &str| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    format!("{what} inconnu : {value}").into(),
                )
            };
            Ok(Op {
                ts: row.get(0)?,
                account: Account::from_kind(
                    AccountKind::of(&account).ok_or_else(|| unknown("compte", &account))?,
                ),
                isin: row.get(2)?,
                name: row.get(3)?,
                kind: match kind.as_str() {
                    "BUY" => Kind::Buy,
                    "SELL" => Kind::Sell,
                    "DIVIDEND" => Kind::Dividend,
                    _ => Kind::Ignore,
                },
                flow: Flow::of(&flow).ok_or_else(|| unknown("flux", &flow))?,
                shares: row.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                amount: row.get(7)?,
                tax: row.get(8)?,
                fee: row.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}
