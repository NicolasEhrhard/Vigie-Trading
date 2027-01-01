//! The bank accounts (PLAN-19): their balances and their operations. Nothing here is added to the
//! investments (D2), nor read by the assistant, the briefing or the reports (D3): a test checks
//! who uses this module.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::banque::{mark_inner, origin_of, Movement};
use crate::error::AppError;

/// Two sums in euros are the same below this.
const SAME: f64 = 0.005;

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub id: String,
    pub day: NaiveDate,
    pub amount: f64,
    pub label: String,
    pub category: Option<String>,
    /// Authorised by the bank, not booked yet.
    pub pending: bool,
}

/// What was read of an account, whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub account: String,
    pub balance: f64,
    /// The first day asked.
    pub from: NaiveDate,
    pub operations: Vec<Operation>,
}

/// What a reading changed, without any figure of the account: it goes to the log (D3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub added: usize,
    /// Booked operations of the days read that the bank does not show any more. They are kept (D9).
    pub missing: usize,
    /// Whether the new operations explain how the balance moved; `None` for a first reading.
    pub explained: Option<bool>,
    /// The same, with what the payments in waiting changed.
    pub explained_with_pending: Option<bool>,
}

/// What is known of an account.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub balance: f64,
    pub read_at: i64,
    /// Booked operations.
    pub operations: usize,
    pub pending: usize,
    /// The day of the oldest operation.
    pub since: Option<NaiveDate>,
}

/// A day, as the base writes it.
fn read_day(text: &str) -> Result<NaiveDate, AppError> {
    text.parse()
        .map_err(|_| AppError::Invalid("a day of the bank cannot be read".into()))
}

fn booked(
    conn: &Connection,
    account: &str,
) -> Result<BTreeMap<String, (NaiveDate, f64, String)>, AppError> {
    let mut statement = conn.prepare_cached(
        "SELECT id, day, amount, label FROM bank_operations WHERE account_id = ?1 AND pending = 0",
    )?;
    let mut rows = statement.query([account])?;
    let mut found = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let day = read_day(&row.get::<_, String>(1)?)?;
        found.insert(row.get(0)?, (day, row.get(2)?, row.get(3)?));
    }
    Ok(found)
}

/// Keeps a reading of an account. The caller opens the transaction: every account, or none (D7).
pub fn store(
    conn: &Connection,
    reading: &Reading,
    day: NaiveDate,
    now: i64,
) -> Result<Change, AppError> {
    let account = reading.account.as_str();
    let before = booked(conn, account)?;
    let balance = latest(conn, account)?.map(|(balance, _)| balance);
    let waiting = |conn: &Connection| -> Result<f64, AppError> {
        Ok(conn.query_row(
            "SELECT total(amount) FROM bank_operations WHERE account_id = ?1 AND pending = 1",
            [account],
            |row| row.get(0),
        )?)
    };
    let waited = waiting(conn)?;
    conn.execute(
        "DELETE FROM bank_operations WHERE account_id = ?1 AND pending = 1",
        [account],
    )?;
    // Those the bank showed before, and not now.
    let mut gone: BTreeMap<&String, &(NaiveDate, f64, String)> = before
        .iter()
        .filter(|(id, (day, ..))| {
            *day >= reading.from && reading.operations.iter().all(|read| read.id != **id)
        })
        .collect();
    let (mut added, mut sum) = (0, 0.0);
    for read in &reading.operations {
        if !read.pending && !before.contains_key(&read.id) {
            // The same operation under another identifier is not counted twice.
            let twin = gone
                .iter()
                .find(|(_, (day, amount, label))| {
                    *day == read.day && (amount - read.amount).abs() < SAME && *label == read.label
                })
                .map(|(id, _)| *id);
            if let Some(id) = twin {
                gone.remove(id);
                conn.execute(
                    "DELETE FROM bank_operations WHERE account_id = ?1 AND id = ?2",
                    params![account, id],
                )?;
            } else {
                added += 1;
                sum += read.amount;
            }
        }
        conn.execute(
            "INSERT INTO bank_operations(account_id, id, day, amount, label, category, pending)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account_id, id) DO UPDATE SET day = excluded.day,
               amount = excluded.amount, label = excluded.label, category = excluded.category,
               pending = excluded.pending",
            params![
                account,
                read.id,
                read.day.to_string(),
                read.amount,
                read.label,
                read.category,
                read.pending
            ],
        )?;
    }
    conn.execute(
        "INSERT INTO bank_balances(account_id, day, balance, read_at) VALUES(?1, ?2, ?3, ?4)
         ON CONFLICT(account_id, day) DO UPDATE SET balance = excluded.balance,
           read_at = excluded.read_at",
        params![account, day.to_string(), reading.balance, now],
    )?;
    let rest = balance.map(|before| reading.balance - before - sum);
    let waits = waiting(conn)? - waited;
    Ok(Change {
        added,
        missing: gone.len(),
        explained: rest.map(|rest| rest.abs() < SAME),
        explained_with_pending: rest.map(|rest| (rest - waits).abs() < SAME),
    })
}

/// The balance last read, and when.
pub fn latest(conn: &Connection, account: &str) -> Result<Option<(f64, i64)>, AppError> {
    Ok(conn
        .query_row(
            "SELECT balance, read_at FROM bank_balances WHERE account_id = ?1
             ORDER BY day DESC LIMIT 1",
            [account],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// The day an account was last read.
pub fn last_day(conn: &Connection, account: &str) -> Result<Option<NaiveDate>, AppError> {
    let day: Option<String> = conn.query_row(
        "SELECT max(day) FROM bank_balances WHERE account_id = ?1",
        [account],
        |row| row.get(0),
    )?;
    day.as_deref().map(read_day).transpose()
}

/// `None` while the account was never read.
pub fn summary(conn: &Connection, account: &str) -> Result<Option<Summary>, AppError> {
    let Some((balance, read_at)) = latest(conn, account)? else {
        return Ok(None);
    };
    let (operations, pending, since): (i64, i64, Option<String>) = conn.query_row(
        "SELECT count(*) FILTER (WHERE pending = 0), count(*) FILTER (WHERE pending = 1), min(day)
         FROM bank_operations WHERE account_id = ?1",
        [account],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(Some(Summary {
        balance,
        read_at,
        operations: operations as usize,
        pending: pending as usize,
        since: since.as_deref().map(read_day).transpose()?,
    }))
}

/// Every operation of an account, the latest first.
pub fn operations(conn: &Connection, account: &str) -> Result<Vec<Operation>, AppError> {
    let mut statement = conn.prepare_cached(
        "SELECT id, day, amount, label, category, pending FROM bank_operations
         WHERE account_id = ?1 ORDER BY day DESC, pending DESC, id DESC",
    )?;
    let mut rows = statement.query([account])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(Operation {
            id: row.get(0)?,
            day: read_day(&row.get::<_, String>(1)?)?,
            amount: row.get(2)?,
            label: row.get(3)?,
            category: row.get(4)?,
            pending: row.get(5)?,
        });
    }
    Ok(found)
}

/// The category chosen for each merchant; `None` when it is not a spending.
pub fn categories(conn: &Connection) -> Result<BTreeMap<String, Option<String>>, AppError> {
    let mut statement = conn.prepare_cached("SELECT merchant, category FROM bank_categories")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Chooses the category of a merchant.
pub fn categorise(
    conn: &Connection,
    merchant: &str,
    category: Option<&str>,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO bank_categories(merchant, category) VALUES(?1, ?2)
         ON CONFLICT(merchant) DO UPDATE SET category = excluded.category",
        params![merchant, category],
    )?;
    Ok(())
}

/// Leaves a merchant to the category of the bank.
pub fn uncategorise(conn: &Connection, merchant: &str) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM bank_categories WHERE merchant = ?1",
        [merchant],
    )?;
    Ok(())
}

/// What the brokers received and gave back, those that only moved between them marked. Trade
/// Republic writes the IBAN each deposit comes from; its `TRANSFER_IN` goes from its own account
/// to its PEA.
pub fn broker_movements(conn: &Connection) -> Result<Vec<Movement>, AppError> {
    let mut statement = conn.prepare_cached(
        "SELECT ts, CASE flow WHEN 'WITHDRAWAL' THEN -abs(amount) ELSE abs(amount) END,
                connection_id,
                CASE WHEN json_valid(raw) THEN json_extract(raw, '$.counterparty_iban') END,
                coalesce(broker_type = 'TRANSFER_IN', 0)
           FROM transactions
          WHERE flow IN ('DEPOSIT','WITHDRAWAL','PEA_DEPOSIT') AND amount IS NOT NULL
         UNION ALL
         SELECT ts, amount, 'ig', NULL, 0 FROM lev_operations
          WHERE flow IN ('DEPOSIT','WITHDRAWAL')
         UNION ALL
         SELECT unixepoch(day, '12 hours'), gross, 'linxea', NULL, 0
           FROM ins_operations WHERE kind = 'DEPOSIT'",
    )?;
    let rows = statement
        .query_map([], |row| {
            let iban: Option<String> = row.get(3)?;
            let movement = Movement {
                ts: row.get(0)?,
                amount: row.get(1)?,
                broker: row.get(2)?,
                origin: origin_of(iban.as_deref().unwrap_or_default()),
            };
            Ok((movement, row.get::<_, bool>(4)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let (mut movements, to_pea): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    mark_inner(&mut movements);
    let mut to_pea = to_pea.into_iter();
    movements.retain(|_| !to_pea.next().unwrap_or_default());
    Ok(movements)
}

/// Erases everything read of every bank account, and the categories chosen.
pub fn forget(conn: &Connection) -> Result<(), AppError> {
    conn.execute_batch(
        "DELETE FROM bank_operations; DELETE FROM bank_balances; DELETE FROM bank_categories;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn operation(id: &str, on: &str, amount: f64, pending: bool) -> Operation {
        Operation {
            id: id.into(),
            day: day(on),
            amount,
            label: format!("ACHAT {}", id.trim_end_matches('\'')),
            category: None,
            pending,
        }
    }

    fn reading(balance: f64, operations: Vec<Operation>) -> Reading {
        Reading {
            account: "a".into(),
            balance,
            from: day("2026-12-01"),
            operations,
        }
    }

    async fn with_base(test: impl FnOnce(&Connection) + Send + 'static) {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            test(conn);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_history_grows_and_the_payments_in_waiting_are_replaced() {
        with_base(|conn| {
            let first = reading(
                100.0,
                vec![
                    operation("1", "2026-12-01", -20.0, false),
                    operation("p", "2026-12-30", -5.0, true),
                ],
            );
            let change = store(conn, &first, day("2026-12-30"), 10).unwrap();
            assert_eq!((change.added, change.explained), (1, None));
            // The payment is booked under another identifier; the first one left the days read.
            let mut next = reading(
                85.0,
                vec![
                    operation("2", "2026-12-30", -5.0, false),
                    operation("3", "2026-12-31", -10.0, false),
                    operation("q", "2026-12-31", -1.0, true),
                ],
            );
            next.from = day("2026-12-15");
            let change = store(conn, &next, day("2026-12-31"), 20).unwrap();
            assert_eq!(
                change,
                Change {
                    added: 2,
                    missing: 0,
                    explained: Some(true),
                    explained_with_pending: Some(false),
                }
            );
            assert_eq!(
                summary(conn, "a").unwrap(),
                Some(Summary {
                    balance: 85.0,
                    read_at: 20,
                    operations: 3,
                    pending: 1,
                    since: Some(day("2026-12-01")),
                })
            );
            assert_eq!(last_day(conn, "a").unwrap(), Some(day("2026-12-31")));
            assert_eq!(summary(conn, "b").unwrap(), None);
            forget(conn).unwrap();
            assert_eq!(summary(conn, "a").unwrap(), None);
        })
        .await;
    }

    #[tokio::test]
    async fn an_operation_is_kept_once_whatever_its_identifier() {
        with_base(|conn| {
            let all = |ids: [&str; 2]| {
                reading(
                    50.0,
                    ids.map(|id| operation(id, "2026-12-20", -3.0, false))
                        .into(),
                )
            };
            let on = day("2026-12-31");
            store(conn, &all(["1", "2"]), on, 1).unwrap();
            // Read again, then the bank renames the first one.
            for ids in [["1", "2"], ["1'", "2"]] {
                let change = store(conn, &all(ids), on, 2).unwrap();
                assert_eq!((change.added, change.missing), (0, 0));
                assert_eq!(change.explained, Some(true));
                assert_eq!(summary(conn, "a").unwrap().unwrap().operations, 2);
            }
            // What the bank does not show any more stays.
            let change = store(conn, &reading(50.0, vec![]), on, 3).unwrap();
            assert_eq!(change.missing, 2);
            assert_eq!(summary(conn, "a").unwrap().unwrap().operations, 2);
            // A balance that nothing explains is said.
            let change = store(conn, &reading(49.0, vec![]), on, 4).unwrap();
            assert_eq!(change.explained, Some(false));
        })
        .await;
    }

    /// D2 and D3: the figures of the bank are read by its connection and its pages, and by the
    /// card of the connection; by nothing that adds the investments or writes to the assistant.
    #[test]
    fn nothing_else_reads_the_bank() {
        fn walk(folder: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|kind| kind == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    if [
                        "bank_operations",
                        "bank_balances",
                        "bank::",
                        "banque::",
                        "mod banque",
                    ]
                    .iter()
                    .any(|word| text.contains(word))
                    {
                        let name = path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap();
                        found.push(name.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        let mut found = Vec::new();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        walk(&source, &mut found);
        found.sort();
        assert_eq!(
            found,
            [
                "src/bourso/link.rs",
                "src/bourso/link/tests.rs",
                "src/bourso/site.rs",
                "src/db/bank.rs",
                "src/db/mod.rs",
                "src/domain/banque.rs",
                "src/domain/mod.rs",
                "src/lib.rs",
                "src/views/banque.rs",
                "src/views/connexions.rs",
                "src/views/mod.rs",
            ]
        );
    }
}
