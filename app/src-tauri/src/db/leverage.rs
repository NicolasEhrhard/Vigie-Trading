//! The accounts of a leveraged broker (PLAN-9 § 3): what version 10 stores, and how it is read
//! and written. The calculations of the cash accounts read none of it.
//!
//! The functions take a connection: the synchronisation calls them inside one transaction per
//! account, so that a read that fails leaves what was there.

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;
use crate::market::candles::Candle;

#[derive(Debug, Clone, PartialEq)]
pub struct LevAccount {
    /// `<connection>:<id at the broker>`.
    pub id: String,
    pub connection_id: String,
    pub external_id: String,
    /// `CFD` or `SPREADBET`.
    pub kind: String,
    pub label: String,
    pub currency: String,
}

/// The figures of an account at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct LevBalance {
    pub account_id: String,
    pub as_of: i64,
    pub balance: f64,
    /// The margin held by the open positions.
    pub deposit: f64,
    /// The running gain or loss, as the broker says it.
    pub profit_loss: f64,
    pub available: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevInstrument {
    pub epic: String,
    pub name: String,
    pub kind: Option<String>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevPosition {
    pub account_id: String,
    pub deal_id: String,
    pub epic: String,
    /// `BUY` or `SELL`.
    pub direction: String,
    pub size: f64,
    pub open_level: f64,
    pub currency: String,
    pub contract_size: f64,
    pub opened_at: Option<i64>,
    pub stop_level: Option<f64>,
    pub limit_level: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevPrice {
    pub epic: String,
    pub bid: Option<f64>,
    pub offer: Option<f64>,
    pub status: Option<String>,
    pub as_of: i64,
    /// The move of the day, in percent.
    pub day_change: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevOperation {
    /// `<account>:<reference at the broker>`.
    pub id: String,
    pub account_id: String,
    pub ts: i64,
    pub broker_type: String,
    /// A value of `transactions.flow`.
    pub flow: String,
    pub instrument_name: Option<String>,
    pub epic: Option<String>,
    pub size: Option<f64>,
    pub open_level: Option<f64>,
    pub close_level: Option<f64>,
    /// Signed: a gain is positive, a loss negative.
    pub amount: f64,
    pub currency: Option<String>,
    pub raw: String,
}

/// Writes an account, or updates its label and currency.
pub fn upsert_account(conn: &Connection, account: &LevAccount) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO lev_accounts(id, connection_id, external_id, kind, label, currency)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET kind = ?4, label = ?5, currency = ?6",
        params![
            account.id,
            account.connection_id,
            account.external_id,
            account.kind,
            account.label,
            account.currency
        ],
    )?;
    Ok(())
}

/// The accounts of a connection, in the order they were written.
pub fn accounts_of(conn: &Connection, connection_id: &str) -> Result<Vec<LevAccount>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, connection_id, external_id, kind, label, currency FROM lev_accounts
         WHERE connection_id = ?1 ORDER BY rowid",
    )?;
    let rows = statement
        .query_map([connection_id], |row| {
            Ok(LevAccount {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                external_id: row.get(2)?,
                kind: row.get(3)?,
                label: row.get(4)?,
                currency: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Keeps what an account says at one moment. Reading it twice at the same second keeps the last.
pub fn add_balance(conn: &Connection, balance: &LevBalance) -> Result<(), AppError> {
    conn.execute(
        "INSERT OR REPLACE INTO lev_balances(account_id, as_of, balance, deposit, profit_loss, available)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            balance.account_id,
            balance.as_of,
            balance.balance,
            balance.deposit,
            balance.profit_loss,
            balance.available
        ],
    )?;
    Ok(())
}

/// The latest figures of an account; `None` before its first read.
pub fn latest_balance(conn: &Connection, account_id: &str) -> Result<Option<LevBalance>, AppError> {
    Ok(conn
        .query_row(
            "SELECT account_id, as_of, balance, deposit, profit_loss, available FROM lev_balances
             WHERE account_id = ?1 ORDER BY as_of DESC LIMIT 1",
            [account_id],
            |row| {
                Ok(LevBalance {
                    account_id: row.get(0)?,
                    as_of: row.get(1)?,
                    balance: row.get(2)?,
                    deposit: row.get(3)?,
                    profit_loss: row.get(4)?,
                    available: row.get(5)?,
                })
            },
        )
        .optional()?)
}

/// Writes a market, or updates what the broker says of it.
pub fn upsert_instrument(
    conn: &Connection,
    instrument: &LevInstrument,
    now: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO lev_instruments(epic, name, kind, currency, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(epic) DO UPDATE SET name = ?2, kind = COALESCE(?3, kind),
           currency = COALESCE(?4, currency), updated_at = ?5",
        params![
            instrument.epic,
            instrument.name,
            instrument.kind,
            instrument.currency,
            now
        ],
    )?;
    Ok(())
}

/// Replaces the open positions of an account by what the broker says now. The markets they name
/// must be written first.
pub fn replace_positions(
    conn: &Connection,
    account_id: &str,
    positions: &[LevPosition],
) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM lev_positions WHERE account_id = ?1",
        [account_id],
    )?;
    let mut insert = conn.prepare(
        "INSERT INTO lev_positions(account_id, deal_id, epic, direction, size, open_level, currency,
           contract_size, opened_at, stop_level, limit_level)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for position in positions {
        insert.execute(params![
            account_id,
            position.deal_id,
            position.epic,
            position.direction,
            position.size,
            position.open_level,
            position.currency,
            position.contract_size,
            position.opened_at,
            position.stop_level,
            position.limit_level
        ])?;
    }
    Ok(())
}

/// The open positions of an account, in the order they were opened.
pub fn positions_of(conn: &Connection, account_id: &str) -> Result<Vec<LevPosition>, AppError> {
    let mut statement = conn.prepare(
        "SELECT account_id, deal_id, epic, direction, size, open_level, currency, contract_size, opened_at,
           stop_level, limit_level
         FROM lev_positions WHERE account_id = ?1 ORDER BY opened_at IS NULL, opened_at, deal_id",
    )?;
    let rows = statement
        .query_map([account_id], |row| {
            Ok(LevPosition {
                account_id: row.get(0)?,
                deal_id: row.get(1)?,
                epic: row.get(2)?,
                direction: row.get(3)?,
                size: row.get(4)?,
                open_level: row.get(5)?,
                currency: row.get(6)?,
                contract_size: row.get(7)?,
                opened_at: row.get(8)?,
                stop_level: row.get(9)?,
                limit_level: row.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Keeps the last price read of a market.
pub fn upsert_price(conn: &Connection, price: &LevPrice) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO lev_prices(epic, bid, offer, status, as_of, day_change)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(epic) DO UPDATE SET bid = ?2, offer = ?3, status = ?4, as_of = ?5,
           day_change = ?6",
        params![
            price.epic,
            price.bid,
            price.offer,
            price.status,
            price.as_of,
            price.day_change
        ],
    )?;
    Ok(())
}

/// The markets of the open positions of a connection, once each.
pub fn epics_held(conn: &Connection, connection_id: &str) -> Result<Vec<String>, AppError> {
    let mut statement = conn.prepare(
        "SELECT DISTINCT p.epic FROM lev_positions p
         JOIN lev_accounts a ON a.id = p.account_id
         WHERE a.connection_id = ?1 ORDER BY p.epic",
    )?;
    let rows = statement
        .query_map([connection_id], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
}

/// The readings of an account for the day that begins after `last_night`: the last one taken
/// at or before it (where the day starts from), then every later one, the oldest first. When
/// nothing was read before, the first reading of the day stands as the start.
pub fn balances_for_day(
    conn: &Connection,
    account_id: &str,
    last_night: i64,
) -> Result<Vec<LevBalance>, AppError> {
    let mut statement = conn.prepare(
        "SELECT account_id, as_of, balance, deposit, profit_loss, available FROM lev_balances
         WHERE account_id = ?1
           AND as_of >= COALESCE(
             (SELECT MAX(as_of) FROM lev_balances WHERE account_id = ?1 AND as_of <= ?2), 0)
         ORDER BY as_of",
    )?;
    let rows = statement
        .query_map(params![account_id, last_night], |row| {
            Ok(LevBalance {
                account_id: row.get(0)?,
                as_of: row.get(1)?,
                balance: row.get(2)?,
                deposit: row.get(3)?,
                profit_loss: row.get(4)?,
                available: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Keeps, of the readings of an account taken before `before`, the last one of each UTC day: the
/// readings of every minute are for the curve of the day, and only that. Returns how many went.
pub fn thin_balances(conn: &Connection, account_id: &str, before: i64) -> Result<usize, AppError> {
    Ok(conn.execute(
        "DELETE FROM lev_balances WHERE account_id = ?1 AND as_of < ?2 AND as_of NOT IN (
           SELECT MAX(as_of) FROM lev_balances WHERE account_id = ?1 AND as_of < ?2
           GROUP BY as_of / 86400)",
        params![account_id, before],
    )?)
}

/// What Vigie knows of a market, by its code at the broker.
pub fn instrument_of(conn: &Connection, epic: &str) -> Result<Option<LevInstrument>, AppError> {
    Ok(conn
        .query_row(
            "SELECT epic, name, kind, currency FROM lev_instruments WHERE epic = ?1",
            [epic],
            |row| {
                Ok(LevInstrument {
                    epic: row.get(0)?,
                    name: row.get(1)?,
                    kind: row.get(2)?,
                    currency: row.get(3)?,
                })
            },
        )
        .optional()?)
}

pub fn price_of(conn: &Connection, epic: &str) -> Result<Option<LevPrice>, AppError> {
    Ok(conn
        .query_row(
            "SELECT epic, bid, offer, status, as_of, day_change FROM lev_prices WHERE epic = ?1",
            [epic],
            |row| {
                Ok(LevPrice {
                    epic: row.get(0)?,
                    bid: row.get(1)?,
                    offer: row.get(2)?,
                    status: row.get(3)?,
                    as_of: row.get(4)?,
                    day_change: row.get(5)?,
                })
            },
        )
        .optional()?)
}

/// Writes the operations the broker lists. One already there is left as it is, so that reading
/// the same period twice writes nothing twice. Returns how many were new.
pub fn add_operations(conn: &Connection, operations: &[LevOperation]) -> Result<usize, AppError> {
    let mut insert = conn.prepare(
        "INSERT OR IGNORE INTO lev_operations(id, account_id, ts, broker_type, flow, instrument_name,
           epic, size, open_level, close_level, amount, currency, raw)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?;
    let mut added = 0;
    for operation in operations {
        added += insert.execute(params![
            operation.id,
            operation.account_id,
            operation.ts,
            operation.broker_type,
            operation.flow,
            operation.instrument_name,
            operation.epic,
            operation.size,
            operation.open_level,
            operation.close_level,
            operation.amount,
            operation.currency,
            operation.raw
        ])?;
    }
    Ok(added)
}

/// Forgets the operations of an account, before its whole history is written again.
pub fn clear_operations(conn: &Connection, account_id: &str) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM lev_operations WHERE account_id = ?1",
        [account_id],
    )?;
    Ok(())
}

/// The operations of an account, the oldest first.
pub fn operations_of(conn: &Connection, account_id: &str) -> Result<Vec<LevOperation>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, account_id, ts, broker_type, flow, instrument_name, epic, size, open_level,
           close_level, amount, currency, raw
         FROM lev_operations WHERE account_id = ?1 ORDER BY ts, id",
    )?;
    let rows = statement
        .query_map([account_id], |row| {
            Ok(LevOperation {
                id: row.get(0)?,
                account_id: row.get(1)?,
                ts: row.get(2)?,
                broker_type: row.get(3)?,
                flow: row.get(4)?,
                instrument_name: row.get(5)?,
                epic: row.get(6)?,
                size: row.get(7)?,
                open_level: row.get(8)?,
                close_level: row.get(9)?,
                amount: row.get(10)?,
                currency: row.get(11)?,
                raw: row.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The moment of the latest operation of an account, to know where to read the history from.
pub fn last_operation_ts(conn: &Connection, account_id: &str) -> Result<Option<i64>, AppError> {
    Ok(conn.query_row(
        "SELECT MAX(ts) FROM lev_operations WHERE account_id = ?1",
        [account_id],
        |row| row.get(0),
    )?)
}

/// Forgets what a connection stored of its accounts: its accounts, their figures, positions and
/// operations. Markets and prices are not the connection's, and stay. Used when the person
/// connects the same broker to another environment (demonstration or real): the accounts of one
/// are not those of the other, and what was read is only a copy of what the broker says.
pub fn forget_connection(conn: &Connection, connection_id: &str) -> Result<(), AppError> {
    for table in [
        "lev_operations",
        "lev_positions",
        "lev_balances",
        "lev_limits",
        "lev_defence",
    ] {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE account_id IN
                   (SELECT id FROM lev_accounts WHERE connection_id = ?1)"
            ),
            [connection_id],
        )?;
    }
    conn.execute(
        "DELETE FROM lev_accounts WHERE connection_id = ?1",
        [connection_id],
    )?;
    Ok(())
}

/// The candles kept of a market in one unit of the chart, the oldest first.
pub fn candles_of(conn: &Connection, epic: &str, unit: &str) -> Result<Vec<Candle>, AppError> {
    let mut statement = conn.prepare(
        "SELECT t, o, h, l, c, v FROM lev_candles WHERE epic = ?1 AND unit = ?2 ORDER BY t",
    )?;
    let rows = statement
        .query_map([epic, unit], |row| {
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

/// Completes a series with what was just read: what was kept from the first candle read on is
/// replaced, so that the candle that was still forming is not kept twice. `whole` forgets the
/// series first, when what is read does not reach back to it.
pub fn write_candles(
    conn: &Connection,
    epic: &str,
    unit: &str,
    candles: &[Candle],
    whole: bool,
) -> Result<(), AppError> {
    let Some(first) = candles.first() else {
        return Ok(());
    };
    conn.execute(
        "DELETE FROM lev_candles WHERE epic = ?1 AND unit = ?2 AND (?3 OR t >= ?4)",
        params![epic, unit, whole, first.t],
    )?;
    let mut insert = conn.prepare(
        "INSERT OR REPLACE INTO lev_candles(epic, unit, t, o, h, l, c, v)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for candle in candles {
        insert.execute(params![
            epic, unit, candle.t, candle.o, candle.h, candle.l, candle.c, candle.v
        ])?;
    }
    Ok(())
}

impl LevBalance {
    /// What the account is worth: its funds plus the gains and losses in progress (PLAN-9 D5).
    /// Never the exposure of its positions.
    pub fn capital(&self) -> f64 {
        self.balance + self.profit_loss
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const EPIC: &str = "XX.D.FICTIF.A.IP";

    fn account() -> LevAccount {
        LevAccount {
            id: "ig:AAAAA".into(),
            connection_id: "ig".into(),
            external_id: "AAAAA".into(),
            kind: "SPREADBET".into(),
            label: "Spread bet".into(),
            currency: "EUR".into(),
        }
    }

    fn instrument() -> LevInstrument {
        LevInstrument {
            epic: EPIC.into(),
            name: "Marché fictif A".into(),
            kind: Some("INDICES".into()),
            currency: Some("EUR".into()),
        }
    }

    fn position(deal: &str, direction: &str) -> LevPosition {
        LevPosition {
            account_id: "ig:AAAAA".into(),
            deal_id: deal.into(),
            epic: EPIC.into(),
            direction: direction.into(),
            size: 2.0,
            open_level: 7500.0,
            currency: "EUR".into(),
            contract_size: 1.0,
            opened_at: Some(900),
            stop_level: None,
            limit_level: None,
        }
    }

    fn operation(id: &str) -> LevOperation {
        LevOperation {
            id: format!("ig:AAAAA:{id}"),
            account_id: "ig:AAAAA".into(),
            ts: 1000,
            broker_type: "DEAL".into(),
            flow: "NONE".into(),
            instrument_name: Some("Marché fictif A".into()),
            epic: None,
            size: Some(5.0),
            open_level: Some(7480.0),
            close_level: Some(7505.1),
            amount: 125.5,
            currency: Some("EUR".into()),
            raw: "{}".into(),
        }
    }

    #[tokio::test]
    async fn an_account_its_balances_and_its_positions_round_trip() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_account(conn, &account())?;
            // Writing it again updates it, never doubles it.
            let mut renamed = account();
            renamed.label = "Spread bet 2".into();
            upsert_account(conn, &renamed)?;
            let accounts = accounts_of(conn, "ig")?;
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].label, "Spread bet 2");
            assert!(accounts_of(conn, "tr")?.is_empty());

            assert_eq!(latest_balance(conn, "ig:AAAAA")?, None);
            for (as_of, profit_loss) in [(100, 1.0), (200, -180.25)] {
                add_balance(
                    conn,
                    &LevBalance {
                        account_id: "ig:AAAAA".into(),
                        as_of,
                        balance: 10000.0,
                        deposit: 1250.5,
                        profit_loss,
                        available: 8569.25,
                    },
                )?;
            }
            let latest = latest_balance(conn, "ig:AAAAA")?.unwrap();
            assert_eq!((latest.as_of, latest.profit_loss), (200, -180.25));

            upsert_instrument(conn, &instrument(), 50)?;
            replace_positions(
                conn,
                "ig:AAAAA",
                &[position("D1", "BUY"), position("D2", "SELL")],
            )?;
            assert_eq!(positions_of(conn, "ig:AAAAA")?.len(), 2);
            // A read replaces the positions whole: what closed is gone.
            replace_positions(conn, "ig:AAAAA", &[position("D2", "SELL")])?;
            let kept = positions_of(conn, "ig:AAAAA")?;
            assert_eq!(kept.len(), 1);
            assert_eq!(kept[0].direction, "SELL");
            replace_positions(conn, "ig:AAAAA", &[])?;
            assert!(positions_of(conn, "ig:AAAAA")?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_market_keeps_what_it_knew_when_a_read_leaves_a_field_out() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_instrument(conn, &instrument(), 50)?;
            let mut bare = instrument();
            bare.name = "Marché fictif A (2)".into();
            bare.kind = None;
            bare.currency = None;
            upsert_instrument(conn, &bare, 60)?;
            let row: (String, Option<String>, Option<String>, i64) = conn.query_row(
                "SELECT name, kind, currency, updated_at FROM lev_instruments WHERE epic = ?1",
                [EPIC],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
            assert_eq!(
                row,
                (
                    "Marché fictif A (2)".to_owned(),
                    Some("INDICES".to_owned()),
                    Some("EUR".to_owned()),
                    60
                )
            );
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn prices_keep_the_last_read() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_instrument(conn, &instrument(), 50)?;
            assert_eq!(price_of(conn, EPIC)?, None);
            for (as_of, bid) in [(100, 7600.0), (160, 7610.0)] {
                upsert_price(
                    conn,
                    &LevPrice {
                        epic: EPIC.into(),
                        bid: Some(bid),
                        offer: Some(bid + 1.0),
                        status: Some("TRADEABLE".into()),
                        as_of,
                        day_change: None,
                    },
                )?;
            }
            let price = price_of(conn, EPIC)?.unwrap();
            assert_eq!(
                (price.as_of, price.bid, price.offer),
                (160, Some(7610.0), Some(7611.0))
            );
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn reading_the_same_operations_twice_writes_them_once() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_account(conn, &account())?;
            let batch = [operation("R1"), operation("R2")];
            assert_eq!(add_operations(conn, &batch)?, 2);
            assert_eq!(add_operations(conn, &batch)?, 0);
            assert_eq!(
                add_operations(conn, &[operation("R2"), operation("R3")])?,
                1
            );
            let kept = operations_of(conn, "ig:AAAAA")?;
            assert_eq!(kept.len(), 3);
            assert_eq!(kept[0], operation("R1"));
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_position_on_an_unknown_market_is_refused_and_leaves_the_others() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_account(conn, &account())?;
            upsert_instrument(conn, &instrument(), 50)?;
            replace_positions(conn, "ig:AAAAA", &[position("D1", "BUY")])?;
            let mut unknown = position("D9", "BUY");
            unknown.epic = "INCONNU".into();
            // The caller runs this inside a transaction: the refusal rolls it all back.
            let tx = conn.unchecked_transaction()?;
            assert!(replace_positions(&tx, "ig:AAAAA", &[position("D2", "BUY"), unknown]).is_err());
            drop(tx);
            let kept = positions_of(conn, "ig:AAAAA")?;
            assert_eq!(kept.len(), 1);
            assert_eq!(kept[0].deal_id, "D1");
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_history_is_read_from_the_latest_operation() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_account(conn, &account())?;
            assert_eq!(last_operation_ts(conn, "ig:AAAAA")?, None);
            let mut later = operation("2");
            later.ts = 2000;
            add_operations(conn, &[operation("1"), later])?;
            assert_eq!(last_operation_ts(conn, "ig:AAAAA")?, Some(2000));
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_readings_of_every_minute_are_thinned_to_one_a_day_after_a_while() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            upsert_account(conn, &account())?;
            let day = 86_400;
            // Three readings on day 10 (UTC), two on day 11, two on day 12.
            for (as_of, balance) in [
                (10 * day + 100, 1.0),
                (10 * day + 200, 2.0),
                (10 * day + 300, 3.0),
                (11 * day + 100, 4.0),
                (11 * day + 200, 5.0),
                (12 * day + 100, 6.0),
                (12 * day + 200, 7.0),
            ] {
                add_balance(
                    conn,
                    &LevBalance {
                        account_id: "ig:AAAAA".into(),
                        as_of,
                        balance,
                        deposit: 0.0,
                        profit_loss: 0.0,
                        available: 0.0,
                    },
                )?;
            }
            // Before the middle of day 12: the last reading of days 10 and 11 stays, day 12 is whole.
            assert_eq!(thin_balances(conn, "ig:AAAAA", 12 * day)?, 3);
            let kept: Vec<f64> = conn
                .prepare(
                    "SELECT balance FROM lev_balances WHERE account_id = 'ig:AAAAA' ORDER BY as_of",
                )?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            assert_eq!(kept, [3.0, 5.0, 6.0, 7.0]);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_markets_held_are_listed_once_whatever_the_account() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let other = LevAccount {
                id: "ig:BBBBB".into(),
                external_id: "BBBBB".into(),
                ..account()
            };
            upsert_account(conn, &account())?;
            upsert_account(conn, &other)?;
            upsert_instrument(conn, &instrument(), 1)?;
            for (id, deal) in [("ig:AAAAA", "D1"), ("ig:BBBBB", "D2")] {
                let mut held = position(deal, "BUY");
                held.account_id = id.into();
                replace_positions(conn, id, &[held])?;
            }
            assert_eq!(epics_held(conn, "ig")?, [EPIC]);
            assert!(epics_held(conn, "another")?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn forgetting_a_connection_leaves_the_markets_and_the_other_connections() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let mut other = account();
            other.id = "autre:ZZZ".into();
            other.connection_id = "autre".into();
            other.external_id = "ZZZ".into();
            upsert_account(conn, &account())?;
            upsert_account(conn, &other)?;
            upsert_instrument(conn, &instrument(), 1)?;
            replace_positions(conn, "ig:AAAAA", &[position("D1", "BUY")])?;
            add_operations(conn, &[operation("1")])?;
            add_balance(
                conn,
                &LevBalance {
                    account_id: "ig:AAAAA".into(),
                    as_of: 1,
                    balance: 1.0,
                    deposit: 0.0,
                    profit_loss: 0.0,
                    available: 1.0,
                },
            )?;
            replace_positions(conn, "autre:ZZZ", &[])?;
            forget_connection(conn, "ig")?;
            assert!(accounts_of(conn, "ig")?.is_empty());
            assert!(positions_of(conn, "ig:AAAAA")?.is_empty());
            assert!(operations_of(conn, "ig:AAAAA")?.is_empty());
            assert!(latest_balance(conn, "ig:AAAAA")?.is_none());
            assert_eq!(accounts_of(conn, "autre")?.len(), 1);
            let markets: i64 =
                conn.query_row("SELECT COUNT(*) FROM lev_instruments", [], |row| row.get(0))?;
            assert_eq!(markets, 1);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[test]
    fn the_capital_is_the_funds_plus_the_gains_in_progress() {
        let balance = LevBalance {
            account_id: "ig:AAAAA".into(),
            as_of: 1,
            balance: 10_000.0,
            deposit: 1_250.5,
            profit_loss: -180.25,
            available: 8_569.25,
        };
        // The margin held is not a part of what is added.
        assert_eq!(balance.capital(), 9_819.75);
    }
    #[tokio::test]
    async fn a_series_of_candles_is_completed_without_a_double() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let candle = |t, c| Candle {
                t,
                o: 1.0,
                h: 2.0,
                l: 0.5,
                c,
                v: 0.0,
            };
            write_candles(conn, EPIC, "1d", &[candle(10, 1.0), candle(20, 1.1)], true).unwrap();
            write_candles(conn, EPIC, "1d", &[candle(20, 1.2), candle(30, 1.3)], false).unwrap();
            let kept = candles_of(conn, EPIC, "1d").unwrap();
            assert_eq!(kept, [candle(10, 1.0), candle(20, 1.2), candle(30, 1.3)]);
            // Nothing read changes nothing; a series read whole replaces the old one.
            write_candles(conn, EPIC, "1d", &[], true).unwrap();
            assert_eq!(candles_of(conn, EPIC, "1d").unwrap().len(), 3);
            write_candles(conn, EPIC, "1d", &[candle(90, 2.0)], true).unwrap();
            assert_eq!(candles_of(conn, EPIC, "1d").unwrap(), [candle(90, 2.0)]);
            assert!(candles_of(conn, EPIC, "1h").unwrap().is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }
}
