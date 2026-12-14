//! « Radar » (PLAN-5 § 5.4): the cached figures first, the network only when a feed was
//! turned on and is due. Nothing here knows what is held, but the facultative sensitivity.

use std::collections::BTreeMap;

use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::State;

use crate::db::macro_data::{self as store, Status, Stored, Written};
use crate::db::repo;
use crate::domain::calendar;
use crate::domain::macro_data::{
    self, Curve, Frequency, Points, Range, Reading, Sensitivity, Spread, Unit, SERIES,
};
use crate::error::AppError;
use crate::market::macro_data::{requests, Feed, FEEDS};
use crate::state::AppState;

/// How far ahead the calendar looks.
const AHEAD: u64 = 30;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesView {
    id: &'static str,
    label: &'static str,
    source: &'static str,
    unit: Unit,
    frequency: Frequency,
    stale_days: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reading: Option<Reading>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedView {
    source: &'static str,
    dataset: &'static str,
    setting: &'static str,
    label: &'static str,
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<Status>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarView {
    feeds: Vec<FeedView>,
    series: Vec<SeriesView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    curve: Option<Curve>,
    /// The curve at the start of the range, to compare.
    #[serde(skip_serializing_if = "Option::is_none")]
    curve_before: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slope: Option<Spread>,
    #[serde(skip_serializing_if = "Option::is_none")]
    france_germany: Option<Spread>,
}

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

fn stale_setting(id: &str) -> String {
    format!("macro.stale.{id}")
}

fn view(
    conn: &rusqlite::Connection,
    range: Range,
    today: NaiveDate,
) -> Result<RadarView, AppError> {
    let all = store::read(conn)?;
    let empty = Points::new();
    let points = |id: &str| all.get(id).unwrap_or(&empty);
    let mut series = Vec::new();
    for definition in SERIES
        .iter()
        .filter(|series| series.years.is_none() || matches!(series.id, "US_2Y" | "US_10Y"))
    {
        let stale_days = repo::setting_get(conn, &stale_setting(definition.id))?
            .and_then(|text| text.parse().ok())
            .filter(|days| (1..=400).contains(days))
            .unwrap_or_else(|| definition.frequency.stale_days());
        series.push(SeriesView {
            id: definition.id,
            label: definition.label,
            source: definition.source,
            unit: definition.unit,
            frequency: definition.frequency,
            stale_days,
            reading: macro_data::read(definition, points(definition.id), range, today, stale_days),
        });
    }
    let mut feeds = Vec::new();
    for feed in FEEDS {
        feeds.push(FeedView {
            source: feed.source,
            dataset: feed.dataset,
            setting: feed.setting,
            label: feed.label,
            enabled: enabled(conn, feed)?,
            status: store::status(conn, feed.source, feed.dataset)?,
        });
    }
    let curve = macro_data::curve(&all, today);
    let before = curve
        .as_ref()
        .and_then(|curve| curve.day.parse::<NaiveDate>().ok())
        .and_then(|day| day.checked_sub_days(Days::new(range.days())));
    Ok(RadarView {
        curve_before: before.and_then(|day| macro_data::curve(&all, day)),
        curve,
        slope: macro_data::spread(points("US_10Y"), points("US_2Y")),
        france_germany: macro_data::spread(points("FR10Y"), points("DE10Y")),
        feeds,
        series,
    })
}

fn enabled(conn: &rusqlite::Connection, feed: Feed) -> Result<bool, AppError> {
    Ok(repo::setting_get(conn, feed.setting)?.as_deref() == Some("1"))
}

#[tauri::command]
pub async fn macro_get(state: State<'_, AppState>, range: Range) -> Result<RadarView, AppError> {
    let today = today();
    state.db.call(move |conn| view(conn, range, today)).await
}

/// Asks the feeds turned on and due; with none turned on, nothing leaves the computer. The
/// outcome of each is kept: the screen reads it with the figures.
#[tauri::command]
pub async fn macro_refresh(state: State<'_, AppState>, asked: bool) -> Result<(), AppError> {
    let now = Utc::now().timestamp();
    let today = today();
    for feed in FEEDS {
        let (due, first) = state
            .db
            .call(move |conn| {
                if !enabled(conn, feed)? {
                    return Ok((false, false));
                }
                let status = store::status(conn, feed.source, feed.dataset)?;
                let first = status
                    .as_ref()
                    .is_none_or(|status| status.last_success.is_none());
                Ok((store::due(status.as_ref(), now, asked), first))
            })
            .await?;
        if !due {
            continue;
        }
        let outcome = state
            .market
            .macro_feed(feed, &requests(feed, first, today))
            .await;
        state
            .db
            .call(move |conn| match outcome {
                Ok(found) => {
                    let code = if found.is_empty() { "EMPTY" } else { "OK" };
                    store::write(conn, &found, now)?;
                    store::status_set(conn, feed.source, feed.dataset, now, code, None)
                }
                Err(failure) => store::status_set(
                    conn,
                    feed.source,
                    feed.dataset,
                    now,
                    &failure.code,
                    failure.retry_after,
                ),
            })
            .await?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarView {
    from: NaiveDate,
    to: NaiveDate,
    events: Vec<Stored>,
    /// The last day known of each zone; a zone absent was never imported.
    coverage: BTreeMap<String, String>,
}

#[tauri::command]
pub async fn calendar_get(state: State<'_, AppState>) -> Result<CalendarView, AppError> {
    let from = today();
    let to = from.checked_add_days(Days::new(AHEAD)).unwrap_or(from);
    state
        .db
        .call(move |conn| {
            Ok(CalendarView {
                events: store::events(conn, from, to)?,
                coverage: store::coverage(conn)?,
                from,
                to,
            })
        })
        .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarReport {
    read: usize,
    rejected: Vec<String>,
    #[serde(flatten)]
    written: Written,
}

/// Reads a CSV or ICS file; without `commit` only says what it would change. `zone` is the
/// one of an ICS file, which does not tell it.
#[tauri::command]
pub async fn calendar_import(
    state: State<'_, AppState>,
    text: String,
    zone: String,
    commit: bool,
) -> Result<CalendarReport, AppError> {
    if text.len() > 2_000_000 {
        return Err(AppError::Invalid("Fichier trop gros.".into()));
    }
    let ics = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("BEGIN:VCALENDAR");
    let import = if ics {
        calendar::read_ics(&text, &zone)
    } else {
        calendar::read_csv(&text)
    }
    .map_err(AppError::Invalid)?;
    let now = Utc::now().timestamp();
    let source = if ics {
        format!("ICS_{}", if zone == "EA" { "EA" } else { "US" })
    } else {
        "CSV".to_owned()
    };
    let read = import.events.len();
    let written = state
        .db
        .call(move |conn| store::events_write(conn, &source, &import.events, now, commit))
        .await?;
    Ok(CalendarReport {
        read,
        rejected: import.rejected,
        written,
    })
}

#[tauri::command]
pub async fn calendar_clear(state: State<'_, AppState>) -> Result<usize, AppError> {
    state.db.call(|conn| store::events_clear(conn)).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitivityView {
    #[serde(skip_serializing_if = "Option::is_none")]
    found: Option<Sensitivity>,
    /// Pairs there were when there are too few.
    #[serde(skip_serializing_if = "Option::is_none")]
    pairs: Option<usize>,
}

/// The weeks of all accounts against the weeks of the US ten year yield.
#[tauri::command]
pub async fn macro_sensitivity(state: State<'_, AppState>) -> Result<SensitivityView, AppError> {
    let today = today();
    state
        .db
        .call(move |conn| {
            let returns = crate::views::bilan::portfolio_returns(conn, "ALL", today)?;
            let all = store::read(conn)?;
            let yields = all.get("US_10Y").cloned().unwrap_or_default();
            Ok(match macro_data::sensitivity(&returns, &yields, today) {
                Ok(found) => SensitivityView {
                    found: Some(found),
                    pairs: None,
                },
                Err(pairs) => SensitivityView {
                    found: None,
                    pairs: Some(pairs),
                },
            })
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::domain::macro_data::Observation;

    fn observation(period: &str, value: f64) -> Observation {
        Observation {
            series: "US_10Y",
            period: period.into(),
            value,
            status: None,
        }
    }

    #[tokio::test]
    async fn keeps_revisions_and_waits_as_the_source_asks() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            assert_eq!(
                store::write(conn, &[observation("2026-12-10", 4.10)], 1)?,
                1
            );
            assert_eq!(
                store::write(conn, &[observation("2026-12-10", 4.10)], 2)?,
                0
            );
            assert_eq!(
                store::write(conn, &[observation("2026-12-10", 4.12)], 3)?,
                1
            );
            assert_eq!(store::read(conn)?["US_10Y"]["2026-12-10"], 4.12);
            // Offline later: what was read is still there.
            store::status_set(conn, "TREASURY", "yield_curve", 100, "NETWORK", None)?;
            let shown = view(conn, Range::Month, "2026-12-14".parse().unwrap())?;
            let ten = shown.series.iter().find(|one| one.id == "US_10Y").unwrap();
            assert_eq!(ten.reading.as_ref().unwrap().last.value, 4.12);
            assert!(shown.feeds.iter().all(|feed| !feed.enabled));

            let after =
                |conn: &rusqlite::Connection| store::status(conn, "TREASURY", "yield_curve");
            let failed = after(conn)?.unwrap();
            assert!(!store::due(Some(&failed), 101, false));
            assert!(store::due(Some(&failed), 101, true));
            assert!(store::due(Some(&failed), 100 + 3_600, false));
            store::status_set(
                conn,
                "TREASURY",
                "yield_curve",
                200,
                "HTTP_429",
                Some(7_200),
            )?;
            let limited = after(conn)?.unwrap();
            assert!(!store::due(Some(&limited), 200 + 7_199, true));
            assert!(store::due(Some(&limited), 200 + 7_200, true));
            store::status_set(conn, "TREASURY", "yield_curve", 300, "HTTP_403", None)?;
            assert!(!store::due(after(conn)?.as_ref(), 300 + 86_399, false));
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn previews_an_import_then_applies_moves_and_cancellations() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let ics = |date: &str, sequence: i64, status: &str| {
                calendar::read_ics(
                    &format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nDTSTART;VALUE=DATE:{date}\nSEQUENCE:{sequence}\n{status}SUMMARY:CPI\nEND:VEVENT\nEND:VCALENDAR\n"),
                    "US",
                )
                .unwrap()
                .events
            };
            let from: NaiveDate = "2027-01-01".parse().unwrap();
            let to: NaiveDate = "2027-02-01".parse().unwrap();
            let preview = store::events_write(conn, "ICS_US", &ics("20270113", 1, ""), 1, false)?;
            assert_eq!(preview.added, 1);
            assert!(store::events(conn, from, to)?.is_empty());
            store::events_write(conn, "ICS_US", &ics("20270113", 1, ""), 1, true)?;
            let moved = store::events_write(conn, "ICS_US", &ics("20270114", 2, ""), 2, true)?;
            assert_eq!(moved.moved, 1);
            assert_eq!(store::events(conn, from, to)?[0].state, "MOVED");
            // An older file does not take it back.
            let old = store::events_write(conn, "ICS_US", &ics("20270113", 1, ""), 3, true)?;
            assert_eq!(old.unchanged, 1);
            let cancelled = store::events_write(
                conn,
                "ICS_US",
                &ics("20270114", 3, "STATUS:CANCELLED\n"),
                4,
                true,
            )?;
            assert_eq!(cancelled.cancelled, 1);
            let seen = store::events(conn, from, to)?;
            assert_eq!((seen.len(), seen[0].state.as_str()), (1, "CANCELLED"));
            assert_eq!(store::coverage(conn)?["US"], "2027-01-14");
            assert_eq!(store::events_clear(conn)?, 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
