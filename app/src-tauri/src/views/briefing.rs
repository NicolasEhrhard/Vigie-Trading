//! Calls of the briefing (PLAN-5 § 5.10): `briefing_get` reads the local views and the date of
//! the last reading. No network, no Claude, no notification.

use std::collections::HashSet;

use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::db::{convictions, funds, macro_data, repo};
use crate::domain::bilan::paris_day;
use crate::domain::briefing::{self, Item, Kind};
use crate::domain::convictions::State as Verdict;
use crate::error::AppError;
use crate::state::AppState;
use crate::views::{attentes, convictions as conviction_view, evenements};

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
/// Moves worth a line: points of a yield, percent of a currency.
const YIELD_MOVE: f64 = 0.25;
const CURRENCY_MOVE: f64 = 2.0;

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

fn french(value: f64) -> String {
    format!("{value:.2}").replace('.', ",")
}

fn date(day: NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

fn text_of(conn: &Connection, sql: &str) -> Result<Vec<String>, AppError> {
    let mut statement = conn.prepare(sql)?;
    let found = statement
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

fn name_of(conn: &Connection, isin: &str) -> Result<String, AppError> {
    Ok(repo::instrument_get(conn, isin)?.map_or_else(|| isin.to_owned(), |row| row.name))
}

/// Contradicted checks, reviews and scenario horizons: what the user wrote.
fn own_items(conn: &Connection, today: NaiveDate, found: &mut Vec<Item>) -> Result<(), AppError> {
    let near = today.checked_add_days(Days::new(NEAR)).unwrap_or(today);
    for isin in text_of(conn, "SELECT DISTINCT isin FROM conviction_versions")? {
        let versions = convictions::list(conn, &isin)?;
        let Some(version) = versions.iter().find(|one| one.validated_at.is_some()) else {
            continue;
        };
        let name = name_of(conn, &isin)?;
        let reported = attentes::read_known(conn, &isin)?.reported;
        for check in &version.text.checks {
            let Some(seen) = conviction_view::measured(check, &reported) else {
                continue;
            };
            if seen.state != Verdict::Contradicted {
                continue;
            }
            let latest = seen.values.first().map(|(end, _)| *end);
            found.push(Item {
                key: format!("crit:{isin}:{}:{latest:?}", check.key),
                kind: Kind::Contradicted,
                day: latest,
                title: format!(
                    "{name} : critère contredit par les publications, « {} »",
                    check.text
                ),
                source: "résultats publiés et ta conviction".to_owned(),
                isin: Some(isin.clone()),
                private: true,
            });
        }
        if let Some(day) = version.text.next_review.filter(|day| *day <= near) {
            found.push(Item {
                key: format!("review:{isin}:{day}"),
                kind: Kind::Deadline,
                day: Some(day),
                title: format!("{name} : revue de ta conviction prévue le {}", date(day)),
                source: "ta conviction".to_owned(),
                isin: Some(isin.clone()),
                private: true,
            });
        }
    }
    let mut statement = conn.prepare(
        "SELECT s.isin, s.horizon FROM scenario_sets s
         WHERE s.revision = (SELECT max(revision) FROM scenario_sets o WHERE o.isin = s.isin)",
    )?;
    let sets: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (isin, horizon) in sets {
        let Ok(day) = horizon.parse::<NaiveDate>() else {
            continue;
        };
        if day <= near {
            found.push(Item {
                key: format!("scenario:{isin}:{day}"),
                kind: Kind::Deadline,
                day: Some(day),
                title: format!(
                    "{} : tes scénarios arrivent à échéance le {}",
                    name_of(conn, &isin)?,
                    date(day)
                ),
                source: "tes scénarios".to_owned(),
                isin: Some(isin),
                private: true,
            });
        }
    }
    Ok(())
}

fn publications(
    conn: &Connection,
    scope: &str,
    since: NaiveDate,
    today: NaiveDate,
    found: &mut Vec<Item>,
) -> Result<(), AppError> {
    let oldest = today
        .checked_sub_days(Days::new(RECENT_PERIOD))
        .unwrap_or(today);
    for isin in evenements::agenda_isins(conn, scope)? {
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
    scope: &str,
    since_at: i64,
    found: &mut Vec<Item>,
) -> Result<(), AppError> {
    let traded: Option<(i64, i64)> = conn
        .query_row(
            "SELECT count(DISTINCT t.isin), max(t.ts) FROM transactions t
             JOIN accounts a ON a.id = t.account_id
             WHERE t.ts > ?1 AND t.kind IN ('BUY', 'SELL') AND t.isin IS NOT NULL
               AND (?2 = 'ALL' OR a.kind = ?2)
             HAVING count(*) > 0",
            rusqlite::params![since_at, scope],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((lines, last)) = traded {
        found.push(Item {
            key: format!("trades:{last}"),
            kind: Kind::Exposure,
            day: paris_day(last),
            title: format!("Tes expositions ont changé : achats ou ventes sur {lines} ligne(s)"),
            source: "opérations Trade Republic".to_owned(),
            isin: None,
            private: true,
        });
    }
    for file in funds::list(conn)? {
        if file.imported_at > since_at {
            found.push(Item {
                key: format!("composition:{}", file.id),
                kind: Kind::Exposure,
                day: paris_day(file.imported_at),
                title: format!(
                    "{} : composition mise à jour",
                    name_of(conn, &file.fund_isin)?
                ),
                source: file.source,
                isin: Some(file.fund_isin),
                private: false,
            });
        }
    }
    Ok(())
}

/// Yields and the currency since the last reading, and the dates of the imported calendar.
fn macro_items(
    conn: &Connection,
    since: NaiveDate,
    today: NaiveDate,
    found: &mut Vec<Item>,
    coverage: &mut Vec<String>,
) -> Result<(), AppError> {
    let series = macro_data::read(conn)?;
    let from = since.to_string();
    let mut latest_period = None::<String>;
    for (id, label, source) in [
        ("US_10Y", "Taux américain à 10 ans", "Trésor américain"),
        ("FR10Y", "Taux français à 10 ans", "BCE"),
        ("DE10Y", "Taux allemand à 10 ans", "BCE"),
        ("EURUSD", "Euro contre dollar", "BCE"),
    ] {
        let Some(points) = series.get(id) else {
            continue;
        };
        let Some((period, now)) = points.iter().next_back() else {
            continue;
        };
        latest_period = latest_period.max(Some(period.clone()));
        // The value known at the last reading.
        let Some((_, then)) = points.range(..=from.clone()).next_back() else {
            continue;
        };
        let (moved, text) = if id == "EURUSD" {
            let change = (now / then - 1.0) * 100.0;
            (
                change.abs() >= CURRENCY_MOVE,
                format!("{label} : {} contre {}", french(*now), french(*then)),
            )
        } else {
            (
                (now - then).abs() >= YIELD_MOVE,
                format!("{label} : {} % contre {} %", french(*now), french(*then)),
            )
        };
        if moved {
            found.push(Item {
                key: format!("macro:{id}:{period}"),
                kind: Kind::Macro,
                day: period.parse().ok(),
                title: format!("{text} à ta dernière visite"),
                source: source.to_owned(),
                isin: None,
                private: false,
            });
        }
    }
    coverage.push(match latest_period {
        Some(period) => format!("Taux et change : dernière valeur connue du {period}."),
        None => "Aucune donnée de marché : les flux du Radar ne sont pas activés.".to_owned(),
    });
    let near = today.checked_add_days(Days::new(NEAR)).unwrap_or(today);
    for stored in macro_data::events(conn, today, near)? {
        if stored.state == "CANCELLED" {
            continue;
        }
        let day = stored.event.local_date;
        found.push(Item {
            key: format!("event:{}:{}:{day}", stored.source, stored.event.uid),
            kind: Kind::Deadline,
            day: Some(day),
            title: format!("{} le {}", stored.event.title, date(day)),
            source: stored.source,
            isin: None,
            private: false,
        });
    }
    Ok(())
}

/// The keys acknowledged, the oldest first.
fn seen(conn: &Connection) -> Result<Vec<String>, AppError> {
    Ok(repo::setting_get(conn, SEEN)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

pub(crate) fn read(
    conn: &Connection,
    scope: &str,
    today: NaiveDate,
    now: i64,
) -> Result<Briefing, AppError> {
    let read_at = repo::setting_get(conn, READ_AT)?.and_then(|at| at.parse::<i64>().ok());
    let first = today
        .checked_sub_days(Days::new(FIRST_VISIT))
        .unwrap_or(today);
    let since = read_at.and_then(paris_day).unwrap_or(first);
    let since_at = read_at.unwrap_or(now - FIRST_VISIT as i64 * 86_400);
    let mut found = Vec::new();
    let mut coverage = Vec::new();
    own_items(conn, today, &mut found)?;
    publications(conn, scope, since, today, &mut found)?;
    exposure(conn, scope, since_at, &mut found)?;
    let closes: Option<String> =
        conn.query_row("SELECT max(day) FROM tr_daily_close", [], |row| row.get(0))?;
    coverage.push(match closes {
        Some(day) => format!("Trade Republic : derniers cours du {day}."),
        None => "Trade Republic : aucune synchronisation.".to_owned(),
    });
    macro_items(conn, since, today, &mut found, &mut coverage)?;
    // The dates of the companies, from the cache.
    let near = today.checked_add_days(Days::new(NEAR)).unwrap_or(today);
    for line in evenements::upcoming(conn, scope, today)? {
        if line.day > near {
            continue;
        }
        found.push(Item {
            key: format!("agenda:{}:{:?}:{}", line.isin, line.kind, line.day),
            kind: Kind::Deadline,
            day: Some(line.day),
            title: format!("{} : {} le {}", line.name, line.label(), date(line.day)),
            source: "Trade Republic".to_owned(),
            isin: Some(line.isin.clone()),
            private: false,
        });
    }
    let read: HashSet<String> = seen(conn)?.into_iter().collect();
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
    scope: &str,
    keys: Vec<String>,
    today: NaiveDate,
    now: i64,
) -> Result<(), AppError> {
    let mut kept = seen(conn)?;
    kept.retain(|key| !keys.contains(key));
    kept.extend(keys);
    let extra = kept.len().saturating_sub(SEEN_KEPT);
    kept.drain(..extra);
    let json =
        serde_json::to_string(&kept).map_err(|error| AppError::Invalid(error.to_string()))?;
    repo::setting_set(conn, SEEN, &json)?;
    if read(conn, scope, today, now)?.items.is_empty() {
        repo::setting_set(conn, READ_AT, &now.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn briefing_get(state: State<'_, AppState>, scope: String) -> Result<Briefing, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| read(conn, &scope, today, now))
        .await
}

/// The user acknowledges what is on screen.
#[tauri::command]
pub async fn briefing_mark_read(
    state: State<'_, AppState>,
    scope: String,
    keys: Vec<String>,
) -> Result<(), AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| mark(conn, &scope, keys, today, now))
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
            conn.execute(
                "INSERT INTO macro_events(source, uid, kind, zone, title, local_date, state,
                   precision, sequence, modified_at)
                 VALUES('demo', 'u1', 'CPI', 'US', 'Inflation (fictive)', '2026-12-16',
                   'PLANNED', 'DAY', 0, 0)",
                [],
            )?;
            convictions::save(
                conn,
                "X",
                &convictions::Text {
                    horizon: "h".into(),
                    thesis: "t".into(),
                    counter: "c".into(),
                    falsifier: "f".into(),
                    next_review: Some(today),
                    ..Default::default()
                },
                0,
                true,
                now - 100,
            )?;
            let first = read(conn, "ALL", today, now)?;
            assert!(first.first_visit);
            assert_eq!(first.items.len(), 2);
            assert!(first.items.iter().any(|item| item.private));
            assert_eq!(first.coverage.len(), 2);
            let keys = first.items.iter().map(|i| i.key.clone()).collect();
            mark(conn, "ALL", keys, today, now)?;
            let again = read(conn, "ALL", today, now)?;
            assert!(again.items.is_empty());
            assert!(!again.first_visit);
            // A date that moves is a change.
            conn.execute("UPDATE macro_events SET local_date = '2026-12-17'", [])?;
            assert_eq!(read(conn, "ALL", today, now)?.items.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
