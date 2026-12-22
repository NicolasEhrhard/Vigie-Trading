//! Calls of the briefing (PLAN-5 § 5.10): `briefing_get` reads the local views and the date of
//! the last reading. No network, no Claude, no notification.

use std::collections::HashSet;

use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::broker::catalogue::TRADE_REPUBLIC_CONNECTION;
use crate::db::repo::{self, Whose};
use crate::domain::bilan::paris_day;
use crate::domain::briefing::{self, Item, Kind};
use crate::error::AppError;
use crate::state::AppState;
use crate::views::{attentes, evenements};

const READ_AT: &str = "briefing.read_at";
const SEEN: &str = "briefing.seen";
/// Keys kept: old enough ones cannot come back.
const SEEN_KEPT: usize = 500;
/// The window of the first visit, in days.
const FIRST_VISIT: u64 = 30;
/// How far ahead a deadline is near.
const NEAR: u64 = 7;
/// A period closed longer ago than this is not news.
const RECENT_PERIOD: u64 = 150;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Briefing {
    /// The day the changes are counted from.
    since: NaiveDate,
    first_visit: bool,
    items: Vec<Item>,
    waiting: usize,
    /// What the synthesis rests on: an old date is not an absence of change.
    coverage: Vec<String>,
}

fn date(day: NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

fn name_of(conn: &Connection, isin: &str) -> Result<String, AppError> {
    Ok(repo::instrument_get(conn, isin)?.map_or_else(|| isin.to_owned(), |row| row.name))
}

fn publications(
    conn: &Connection,
    whose: &Whose,
    scope: &str,
    since: NaiveDate,
    today: NaiveDate,
    found: &mut Vec<Item>,
) -> Result<(), AppError> {
    let oldest = today
        .checked_sub_days(Days::new(RECENT_PERIOD))
        .unwrap_or(today);
    for isin in evenements::agenda_isins(conn, whose, scope)? {
        let reported = attentes::read_known(conn, &isin)?.reported;
        // Only the latest period: the earlier ones are history.
        let Some(line) = reported.iter().max_by_key(|line| line.period_end) else {
            continue;
        };
        let Some(day) = line.stamp.day() else {
            continue;
        };
        if line.period_end >= oldest && day >= since {
            found.push(Item {
                key: format!("publication:{isin}:{}", line.period_end),
                kind: Kind::Publication,
                day: Some(day),
                title: format!(
                    "{} : résultats de la période close le {}",
                    name_of(conn, &isin)?,
                    date(line.period_end)
                ),
                source: line.source.clone(),
                isin: Some(isin.clone()),
                private: false,
            });
        }
    }
    Ok(())
}

fn exposure(
    conn: &Connection,
    whose: &Whose,
    scope: &str,
    since_at: i64,
    found: &mut Vec<Item>,
) -> Result<(), AppError> {
    let traded: Option<(i64, i64)> = conn
        .query_row(
            "SELECT count(DISTINCT t.isin), max(t.ts) FROM transactions t
             JOIN accounts a ON a.id = t.account_id
             WHERE t.ts > ?1 AND t.kind IN ('BUY', 'SELL') AND t.isin IS NOT NULL
               AND a.family = 'CASH' AND (?2 = 'ALL' OR a.kind = ?2)
               AND (?3 IS NULL OR a.connection_id = ?3)
             HAVING count(*) > 0",
            rusqlite::params![since_at, scope, whose.connection()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((lines, last)) = traded {
        found.push(Item {
            key: format!("trades:{last}"),
            kind: Kind::Exposure,
            day: paris_day(last),
            title: format!("Tes expositions ont changé : achats ou ventes sur {lines} ligne(s)"),
            source: format!("opérations {}", repo::broker_name(conn, whose)?),
            isin: None,
            private: true,
        });
    }
    Ok(())
}

/// What was read is kept for each broker. The key of Trade Republic is the one it always had.
fn key(name: &str, whose: &Whose) -> String {
    match whose.connection() {
        None | Some(TRADE_REPUBLIC_CONNECTION) => name.to_owned(),
        Some(connection) => format!("{name}:{connection}"),
    }
}

/// The keys acknowledged, the oldest first.
fn seen(conn: &Connection, whose: &Whose) -> Result<Vec<String>, AppError> {
    Ok(repo::setting_get(conn, &key(SEEN, whose))?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

pub(crate) fn read(
    conn: &Connection,
    whose: &Whose,
    scope: &str,
    today: NaiveDate,
    now: i64,
) -> Result<Briefing, AppError> {
    let read_at =
        repo::setting_get(conn, &key(READ_AT, whose))?.and_then(|at| at.parse::<i64>().ok());
    let first = today
        .checked_sub_days(Days::new(FIRST_VISIT))
        .unwrap_or(today);
    let since = read_at.and_then(paris_day).unwrap_or(first);
    let since_at = read_at.unwrap_or(now - FIRST_VISIT as i64 * 86_400);
    let mut found = Vec::new();
    let mut coverage = Vec::new();
    publications(conn, whose, scope, since, today, &mut found)?;
    exposure(conn, whose, scope, since_at, &mut found)?;
    let last_close = |table: &str| -> Result<Option<String>, AppError> {
        Ok(
            conn.query_row(&format!("SELECT max(day) FROM {table}"), [], |row| {
                row.get(0)
            })?,
        )
    };
    coverage.push(match whose.connection() {
        None | Some(TRADE_REPUBLIC_CONNECTION) => match last_close("tr_daily_close")? {
            Some(day) => format!("Trade Republic : derniers cours du {day}."),
            None => "Trade Republic : aucune synchronisation.".to_owned(),
        },
        Some(_) => match last_close("market_daily_close")? {
            Some(day) => format!("Derniers cours du {day}."),
            None => "Aucun cours lu.".to_owned(),
        },
    });
    // The dates of the companies, from the cache.
    let near = today.checked_add_days(Days::new(NEAR)).unwrap_or(today);
    for line in evenements::upcoming(conn, whose, scope, today)? {
        if line.day > near {
            continue;
        }
        found.push(Item {
            key: format!("agenda:{}:{:?}:{}", line.isin, line.kind, line.day),
            kind: Kind::Deadline,
            day: Some(line.day),
            title: format!("{} : {} le {}", line.name, line.label(), date(line.day)),
            source: match whose.connection() {
                None | Some(TRADE_REPUBLIC_CONNECTION) => "Trade Republic".to_owned(),
                Some(_) => "Calendrier des sociétés".to_owned(),
            },
            isin: Some(line.isin.clone()),
            private: false,
        });
    }
    let read: HashSet<String> = seen(conn, whose)?.into_iter().collect();
    let (items, waiting) = briefing::select(found, &read);
    Ok(Briefing {
        since,
        first_visit: read_at.is_none(),
        items,
        waiting,
        coverage,
    })
}

/// The last reading only moves once nothing waits: what was not shown yet would otherwise
/// fall before it and be lost.
fn mark(
    conn: &Connection,
    whose: &Whose,
    scope: &str,
    keys: Vec<String>,
    today: NaiveDate,
    now: i64,
) -> Result<(), AppError> {
    let mut kept = seen(conn, whose)?;
    kept.retain(|key| !keys.contains(key));
    kept.extend(keys);
    let extra = kept.len().saturating_sub(SEEN_KEPT);
    kept.drain(..extra);
    let json =
        serde_json::to_string(&kept).map_err(|error| AppError::Invalid(error.to_string()))?;
    repo::setting_set(conn, &key(SEEN, whose), &json)?;
    if read(conn, whose, scope, today, now)?.items.is_empty() {
        repo::setting_set(conn, &key(READ_AT, whose), &now.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn briefing_get(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
) -> Result<Briefing, AppError> {
    let whose = Whose::Of(connection);
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| read(conn, &whose, &scope, today, now))
        .await
}

/// The user acknowledges what is on screen.
#[tauri::command]
pub async fn briefing_mark_read(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    keys: Vec<String>,
) -> Result<(), AppError> {
    let whose = Whose::Of(connection);
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| mark(conn, &whose, &scope, keys, today, now))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn repeats_nothing_once_read_and_says_what_it_rests_on() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let today: NaiveDate = "2026-12-14".parse().unwrap();
            let now = crate::domain::perf::end_of_day(today);
            conn.execute_batch(
                "INSERT INTO accounts(id, kind, label) VALUES('a', 'CTO', 'fictif');",
            )?;
            conn.execute(
                "INSERT INTO transactions(id, account_id, ts, kind, broker_type, isin, amount, raw)
                 VALUES('t', 'a', ?1, 'BUY', 'demo', 'X', 100.0, '{}')",
                [now - 100],
            )?;
            let first = read(conn, &Whose::Every, "ALL", today, now)?;
            assert!(first.first_visit);
            assert_eq!(first.items.len(), 1);
            assert_eq!(first.coverage.len(), 1);
            let keys = first.items.iter().map(|i| i.key.clone()).collect();
            mark(conn, &Whose::Every, "ALL", keys, today, now)?;
            let again = read(conn, &Whose::Every, "ALL", today, now)?;
            assert!(again.items.is_empty());
            assert!(!again.first_visit);
            // A later trade is a change.
            conn.execute("UPDATE transactions SET ts = ?1", [now + 50])?;
            assert_eq!(read(conn, &Whose::Every, "ALL", today, now)?.items.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
