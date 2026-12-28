//! The closes of what is held at a broker that gives no price (PLAN-11 D6): what is wanted, and
//! what was read. `tr_daily_close` is never written from here.

use std::collections::BTreeMap;

use chrono::{Months, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};

use crate::broker::catalogue::{TRADE_REPUBLIC_CONNECTION, XTB};
use crate::db::{connections, insurance, repo};
use crate::domain::insurance::Units;
use crate::error::AppError;

/// Whether the prices of a connection come from the public market, for want of its own.
pub fn from_market(connection: &str) -> bool {
    !connection.is_empty() && connection != TRADE_REPUBLIC_CONNECTION
}

/// An instrument to price for these connections.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    pub isin: String,
    pub held: bool,
    /// Held, watched or with an alert: its price of the day is followed. Else it was only traded,
    /// and its past closes are enough.
    pub followed: bool,
    /// `(unix seconds, price of one share in euros)` of the buys and the sales, oldest first.
    pub trades: Vec<(i64, f64)>,
    /// The symbols the broker gives it.
    pub codes: Vec<String>,
    /// Held in a contract of insurance and nowhere else among these brokers.
    pub insured: Option<Insured>,
}

/// What the statements of insurance say of an instrument (PLAN-14 D6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Insured {
    /// The price of one unit in the last statement, and its day.
    pub units: Units,
    /// Its closes are read from here, for its curve.
    pub since: NaiveDate,
}

/// The curve of a fund starts this long before the first statement that holds it.
const BEFORE_FIRST: Months = Months::new(12);

/// What is held, traded or watched at the brokers without prices, held first, then what the
/// contracts of insurance hold. Empty without such an account or contract.
pub fn wanted(conn: &Connection) -> Result<Vec<Wanted>, AppError> {
    let any: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM accounts WHERE family = 'CASH' AND connection_id <> ?1)",
        [TRADE_REPUBLIC_CONNECTION],
        |row| row.get(0),
    )?;
    let mut found = if any {
        wanted_by_accounts(conn)?
    } else {
        BTreeMap::new()
    };
    for (isin, insured) in insured(conn)? {
        found
            .entry(isin)
            // The place of the other brokers stays the one chosen for them.
            .and_modify(|line| line.followed = true)
            .or_insert(Wanted {
                held: true,
                followed: true,
                insured: Some(insured),
                ..Wanted::default()
            });
    }
    let mut codes = conn.prepare(
        "SELECT code FROM instrument_aliases WHERE broker = ?1 AND isin = ?2 ORDER BY code",
    )?;
    let mut all = Vec::new();
    for (isin, mut line) in found {
        line.codes = codes
            .query_map([XTB, &isin], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        line.isin = isin;
        all.push(line);
    }
    all.sort_by_key(|line| (!line.held, !line.followed));
    Ok(all)
}

/// What the last statement of each contract holds, and what its operations held before.
fn insured(conn: &Connection) -> Result<BTreeMap<String, Insured>, AppError> {
    let mut found = BTreeMap::new();
    for row in connections::list(conn)? {
        for contract in insurance::contracts_of(conn, &row.id)? {
            let statements = insurance::statements_of(conn, contract.id)?;
            let held = statements.last().map_or(&[][..], |last| &last.lines[..]);
            for line in held {
                let (Some(isin), Some(units)) = (&line.isin, line.units) else {
                    continue;
                };
                let first = statements
                    .iter()
                    .find(|one| one.lines.iter().any(|held| held.isin == line.isin))
                    .map_or(units.day, |statement| statement.day.min(units.day));
                let since = first.checked_sub_months(BEFORE_FIRST).unwrap_or(first);
                let entry = found
                    .entry(isin.clone())
                    .or_insert(Insured { units, since });
                entry.since = entry.since.min(since);
                if units.day > entry.units.day {
                    entry.units = units;
                }
            }
            // The curve of the contract needs the closes of what was sold too (PLAN-15 D7).
            let operations = insurance::operations_of(conn, contract.id)?;
            let Some(since) = operations.first().map(|one| one.day) else {
                continue;
            };
            for movement in operations.iter().flat_map(|one| &one.movements) {
                let (Some(isin), Some(count), Some(price)) =
                    (&movement.isin, movement.units, movement.price)
                else {
                    continue;
                };
                let units = Units {
                    count: count.abs(),
                    price,
                    day: movement.day,
                };
                let entry = found
                    .entry(isin.clone())
                    .or_insert(Insured { units, since });
                entry.since = entry.since.min(since);
                if units.day > entry.units.day {
                    entry.units = units;
                }
            }
        }
    }
    Ok(found)
}

fn wanted_by_accounts(conn: &Connection) -> Result<BTreeMap<String, Wanted>, AppError> {
    let mut found: BTreeMap<String, Wanted> = BTreeMap::new();
    let mut held = conn.prepare(
        "SELECT p.isin FROM broker_positions p JOIN accounts a ON a.id = p.account_id
         WHERE p.qty > 0 AND a.family = 'CASH' AND a.connection_id <> ?1",
    )?;
    for isin in held.query_map([TRADE_REPUBLIC_CONNECTION], |row| row.get::<_, String>(0))? {
        let line = found.entry(isin?).or_default();
        line.held = true;
        line.followed = true;
    }
    let mut trades = conn.prepare(
        "SELECT t.isin, t.ts, t.amount / t.shares
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.isin IS NOT NULL AND t.kind IN ('BUY', 'SELL') AND t.shares > 0 AND t.amount > 0
           AND a.family = 'CASH' AND a.connection_id <> ?1
         ORDER BY t.ts, t.id",
    )?;
    for row in trades.query_map([TRADE_REPUBLIC_CONNECTION], |row| {
        Ok((row.get::<_, String>(0)?, (row.get(1)?, row.get(2)?)))
    })? {
        let (isin, trade) = row?;
        found.entry(isin).or_default().trades.push(trade);
    }
    let mut watched = conn.prepare("SELECT DISTINCT isin FROM local_watchlist")?;
    let watched = watched
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for isin in watched.into_iter().chain(repo::alert_isins(conn)?) {
        found.entry(isin).or_default().followed = true;
    }
    Ok(found)
}

/// The closes kept for an instrument: the place they were read at, `symbol|currency`, and their
/// first and last days.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub place: String,
    pub first: NaiveDate,
    pub last: NaiveDate,
}

pub fn kept(conn: &Connection, isin: &str) -> Result<Option<Kept>, AppError> {
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT source, (SELECT MIN(day) FROM market_daily_close WHERE isin = ?1), day
             FROM market_daily_close WHERE isin = ?1 ORDER BY day DESC LIMIT 1",
            [isin],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(row.and_then(|(place, first, last)| {
        Some(Kept {
            place,
            first: first.parse().ok()?,
            last: last.parse().ok()?,
        })
    }))
}

/// Saves the closes read at `place`. Those of another place leave: two places never mix.
pub fn save(
    conn: &mut Connection,
    isin: &str,
    place: &str,
    closes: &[(NaiveDate, f64)],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM market_daily_close WHERE isin = ?1 AND source <> ?2",
        params![isin, place],
    )?;
    for (day, close) in closes {
        tx.execute(
            "INSERT OR REPLACE INTO market_daily_close(isin, day, close, source)
             VALUES(?1, ?2, ?3, ?4)",
            params![isin, day.to_string(), close, place],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn closes(conn: &Connection, isin: &str) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
    let mut statement =
        conn.prepare("SELECT day, close FROM market_daily_close WHERE isin = ?1")?;
    let rows = statement
        .query_map([isin], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, close)| Some((day.parse().ok()?, close)))
        .collect())
}

/// The closes that price what a connection holds: its own, or those of the market.
pub fn closes_for(
    conn: &Connection,
    connection: &str,
    isin: &str,
) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
    if from_market(connection) {
        closes(conn, isin)
    } else {
        repo::closes(conn, isin)
    }
}
