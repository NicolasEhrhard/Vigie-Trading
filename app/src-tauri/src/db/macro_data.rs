//! What the radar keeps: the figures with their revisions, the state of each feed and the
//! imported calendars.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::domain::calendar::Event;
use crate::domain::macro_data::{self, Observation, Points};
use crate::error::AppError;

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub last_try: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_success: Option<i64>,
    pub next_try: i64,
    pub code: String,
}

pub fn status(conn: &Connection, source: &str, dataset: &str) -> Result<Option<Status>, AppError> {
    Ok(conn
        .query_row(
            "SELECT last_try, last_success, next_try, code FROM source_status
             WHERE source = ?1 AND dataset = ?2",
            params![source, dataset],
            |row| {
                Ok(Status {
                    last_try: row.get(0)?,
                    last_success: row.get(1)?,
                    next_try: row.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    code: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Whether a feed is to be asked now. `asked` is the button of the user, who may not wait out
/// our own delays but never the one of the source.
pub fn due(status: Option<&Status>, now: i64, asked: bool) -> bool {
    match status {
        None => true,
        Some(status) if status.code == "HTTP_429" => now >= status.next_try,
        Some(status) => asked || now >= status.next_try,
    }
}

/// Records a try and when the next one of the application itself may come.
pub fn status_set(
    conn: &Connection,
    source: &str,
    dataset: &str,
    now: i64,
    code: &str,
    retry_after: Option<u64>,
) -> Result<(), AppError> {
    let success = (code == "OK" || code == "EMPTY").then_some(now);
    // A day after a success or a refusal; an hour after a passing failure.
    let wait = match code {
        "OK" | "EMPTY" | "HTTP_401" | "HTTP_403" => DAY,
        _ => HOUR,
    };
    let wait = wait.max(
        retry_after
            .and_then(|seconds| i64::try_from(seconds).ok())
            .unwrap_or(0),
    );
    conn.execute(
        "INSERT INTO source_status(source, dataset, last_try, last_success, next_try, code)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(source, dataset) DO UPDATE SET last_try = excluded.last_try,
           last_success = COALESCE(excluded.last_success, last_success),
           next_try = excluded.next_try, code = excluded.code",
        params![
            source,
            dataset,
            now,
            success,
            now.saturating_add(wait),
            code
        ],
    )?;
    Ok(())
}

/// Writes what is new or corrected, in one transaction. An older value stays as a revision.
pub fn write(
    conn: &mut Connection,
    observations: &[Observation],
    now: i64,
) -> Result<usize, AppError> {
    let tx = conn.transaction()?;
    let mut written = 0;
    for one in observations {
        let Some(series) = macro_data::series(one.series) else {
            continue;
        };
        let last: Option<f64> = tx
            .query_row(
                "SELECT value FROM macro_observations
                 WHERE source = ?1 AND series = ?2 AND period = ?3
                 ORDER BY observed_at DESC LIMIT 1",
                params![series.source, series.id, one.period],
                |row| row.get(0),
            )
            .optional()?;
        if last == Some(one.value) {
            continue;
        }
        let unit = match series.unit {
            macro_data::Unit::Percent => "PERCENT",
            macro_data::Unit::UsdPerEur => "USD_PER_EUR",
        };
        written += tx.execute(
            "INSERT OR REPLACE INTO macro_observations(source, series, period, observed_at,
                value, unit, frequency, status)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                series.source,
                series.id,
                one.period,
                now,
                one.value,
                unit,
                series.frequency.as_str(),
                one.status
            ],
        )?;
    }
    tx.commit()?;
    Ok(written)
}

/// The last value of each period of each series.
pub fn read(conn: &Connection) -> Result<BTreeMap<&'static str, Points>, AppError> {
    let mut statement = conn.prepare(
        "SELECT series, period, value FROM macro_observations ORDER BY series, period, observed_at",
    )?;
    let mut rows = statement.query([])?;
    let mut found: BTreeMap<&'static str, Points> = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if let Some(series) = macro_data::series(&id) {
            found
                .entry(series.id)
                .or_default()
                .insert(row.get(1)?, row.get(2)?);
        }
    }
    Ok(found)
}

/// An imported event with the state it is in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    #[serde(flatten)]
    pub event: Event,
    pub source: String,
    /// PLANNED, MOVED or CANCELLED.
    pub state: String,
    pub modified_at: i64,
}

/// What an import changed.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Written {
    pub added: usize,
    pub moved: usize,
    pub cancelled: usize,
    pub unchanged: usize,
}

/// Applies an imported calendar. An older sequence never takes the place of a newer one.
pub fn events_write(
    conn: &mut Connection,
    source: &str,
    events: &[Event],
    now: i64,
    commit: bool,
) -> Result<Written, AppError> {
    let tx = conn.transaction()?;
    let mut written = Written::default();
    for event in events {
        let before: Option<(String, Option<i64>, i64, String)> = tx
            .query_row(
                "SELECT local_date, instant, sequence, state FROM macro_events
                 WHERE source = ?1 AND uid = ?2",
                params![source, event.uid],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let date = event.local_date.to_string();
        let state = match &before {
            Some((.., sequence, _)) if *sequence > event.sequence => {
                written.unchanged += 1;
                continue;
            }
            _ if event.cancelled => "CANCELLED",
            Some((day, instant, ..)) if *day != date || *instant != event.instant => "MOVED",
            Some((.., state)) if state == "MOVED" => "MOVED",
            _ => "PLANNED",
        };
        match &before {
            None => written.added += 1,
            Some((day, instant, _, old)) => {
                if state == "CANCELLED" && old != "CANCELLED" {
                    written.cancelled += 1;
                } else if *day != date || *instant != event.instant {
                    written.moved += 1;
                } else {
                    written.unchanged += 1;
                }
            }
        }
        tx.execute(
            "INSERT INTO macro_events(source, uid, kind, zone, title, local_date, timezone,
                instant, precision, modified_at, sequence, state, url)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(source, uid) DO UPDATE SET kind = excluded.kind, zone = excluded.zone,
               title = excluded.title, local_date = excluded.local_date,
               timezone = excluded.timezone, instant = excluded.instant,
               precision = excluded.precision, modified_at = excluded.modified_at,
               sequence = excluded.sequence, state = excluded.state, url = excluded.url",
            params![
                source,
                event.uid,
                event.kind,
                event.zone,
                event.title,
                date,
                event.timezone,
                event.instant,
                if event.instant.is_some() {
                    "TIME"
                } else {
                    "DAY"
                },
                now,
                event.sequence,
                state,
                event.url
            ],
        )?;
    }
    if commit {
        tx.commit()?;
    }
    Ok(written)
}

/// The events of a span of days, the earliest first.
pub fn events(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Vec<Stored>, AppError> {
    let mut statement = conn.prepare(
        "SELECT source, uid, kind, zone, title, local_date, timezone, instant, sequence, state,
                url, modified_at
         FROM macro_events WHERE local_date BETWEEN ?1 AND ?2
         ORDER BY local_date, instant, title",
    )?;
    let found = statement
        .query_map(params![from.to_string(), to.to_string()], |row| {
            let state: String = row.get(9)?;
            let kind: String = row.get(2)?;
            let zone: String = row.get(3)?;
            Ok(Stored {
                source: row.get(0)?,
                modified_at: row.get(11)?,
                event: Event {
                    uid: row.get(1)?,
                    kind: crate::domain::calendar::kind_named(&kind),
                    zone: match zone.as_str() {
                        "US" => "US",
                        "EA" => "EA",
                        _ => "OTHER",
                    },
                    title: row.get(4)?,
                    local_date: row.get::<_, String>(5)?.parse().unwrap_or_default(),
                    timezone: row.get(6)?,
                    instant: row.get(7)?,
                    sequence: row.get(8)?,
                    cancelled: state == "CANCELLED",
                    url: row.get(10)?,
                },
                state,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

/// The last day each zone is known up to.
pub fn coverage(conn: &Connection) -> Result<BTreeMap<String, String>, AppError> {
    let mut statement =
        conn.prepare("SELECT zone, MAX(local_date) FROM macro_events GROUP BY zone")?;
    let found = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

pub fn events_clear(conn: &Connection) -> Result<usize, AppError> {
    Ok(conn.execute("DELETE FROM macro_events", [])?)
}
