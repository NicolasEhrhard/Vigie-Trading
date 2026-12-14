//! « Ma conviction » (PLAN-5 § 5.7): local, typed and validated by the user. Publications
//! only invite to look again.

use std::collections::BTreeMap;

use chrono::{NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::db::convictions::{self as store, Check, Direction, Text, Version};
use crate::db::repo;
use crate::domain::bilan::paris_day;
use crate::domain::convictions::{observe, Observed, Published, Rule, State as Verdict};
use crate::domain::dossier::Metric;
use crate::domain::expectations::Reported;
use crate::error::AppError;
use crate::state::AppState;
use crate::views::attentes::read_known;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    id: i64,
    revision: i64,
    created_at: i64,
}

/// A fact learnt since the last review.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    day: NaiveDate,
    period_end: NaiveDate,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    revision: i64,
    versions: Vec<Version>,
    /// What the published figures say of each measured check of the latest version.
    observed: BTreeMap<String, Observed>,
    /// Publications learnt since the last review or validation.
    news: Vec<News>,
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<NaiveDate>,
    scenarios: Vec<Scenario>,
}

fn figure(line: &Reported, metric: Metric) -> Option<f64> {
    match metric {
        Metric::Eps => line.eps,
        Metric::Revenue => line.revenue,
        Metric::GrossMargin => line.gross_margin,
        Metric::OperatingMargin => line.operating_margin,
    }
}

/// One value per period, the latest known: a corrected result replaces the first one.
fn published(reported: &[Reported], metric: Metric) -> Vec<Published> {
    let mut latest: BTreeMap<(NaiveDate, u8), (i64, Published)> = BTreeMap::new();
    for line in reported {
        let Some(value) = figure(line, metric) else {
            continue;
        };
        let key = (line.period_end, line.period_kind as u8);
        let known = line.stamp.observed_at;
        if latest.get(&key).is_none_or(|(at, _)| known >= *at) {
            let one = Published {
                period_end: line.period_end,
                kind: line.period_kind,
                value,
            };
            latest.insert(key, (known, one));
        }
    }
    latest.into_values().map(|(_, one)| one).collect()
}

pub(crate) fn measured(check: &Check, reported: &[Reported]) -> Option<Observed> {
    let rule = Rule {
        threshold: check.threshold?,
        below: check.direction? == Direction::Below,
        periods: check.periods? as usize,
    };
    Some(observe(rule, &published(reported, check.metric?)))
}

/// The facts a review was made on, kept as text.
fn observation(observed: Option<&Observed>) -> String {
    let Some(observed) = observed else {
        return "Critère sans mesure : jugement personnel.".to_owned();
    };
    if observed.values.is_empty() {
        return "Aucun résultat publié pour cette mesure.".to_owned();
    }
    observed
        .values
        .iter()
        .map(|(end, value)| {
            format!(
                "Période close le {} : {}",
                end.format("%d/%m/%Y"),
                value.to_string().replace('.', ",")
            )
        })
        .collect::<Vec<_>>()
        .join(" ; ")
}

fn scenarios(conn: &Connection, isin: &str) -> Result<Vec<Scenario>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, revision, created_at FROM scenario_sets WHERE isin = ?1
         ORDER BY revision DESC",
    )?;
    let found = statement
        .query_map([isin], |row| {
            Ok(Scenario {
                id: row.get(0)?,
                revision: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

fn read(conn: &Connection, isin: &str) -> Result<View, AppError> {
    let versions = store::list(conn, isin)?;
    let reported = read_known(conn, isin)?.reported;
    let observed = versions
        .first()
        .map(|version| {
            version
                .text
                .checks
                .iter()
                .filter_map(|check| Some((check.key.clone(), measured(check, &reported)?)))
                .collect()
        })
        .unwrap_or_default();
    // The last time the user looked: a review, or the validation of a version.
    let since = versions
        .iter()
        .flat_map(|version| {
            let reviewed = version
                .text
                .checks
                .iter()
                .flat_map(|check| check.reviews.iter().map(|review| review.created_at));
            version.validated_at.into_iter().chain(reviewed)
        })
        .max()
        .and_then(paris_day);
    let mut news: Vec<News> = reported
        .iter()
        .filter_map(|line| {
            let day = line.stamp.day()?;
            (Some(day) > since && since.is_some()).then_some(News {
                day,
                period_end: line.period_end,
            })
        })
        .collect();
    news.sort_by_key(|one| {
        (
            std::cmp::Reverse(one.day),
            std::cmp::Reverse(one.period_end),
        )
    });
    news.dedup();
    Ok(View {
        kind: repo::instrument_get(conn, isin)?.map(|row| row.kind),
        revision: versions.first().map_or(0, |version| version.revision),
        versions,
        observed,
        news,
        since,
        scenarios: scenarios(conn, isin)?,
    })
}

#[tauri::command]
pub async fn conviction_get(state: State<'_, AppState>, isin: String) -> Result<View, AppError> {
    state.db.call(move |conn| read(conn, &isin)).await
}

#[tauri::command]
pub async fn conviction_save(
    state: State<'_, AppState>,
    isin: String,
    input: Text,
    base_revision: i64,
    validate: bool,
) -> Result<i64, AppError> {
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| store::save(conn, &isin, &input, base_revision, validate, now))
        .await
}

/// The verdict is the user's; the facts it is given on are copied by Vigie.
#[tauri::command]
pub async fn review_save(
    state: State<'_, AppState>,
    isin: String,
    check_id: i64,
    verdict: String,
    reason: Option<String>,
) -> Result<(), AppError> {
    let verdict = match verdict.as_str() {
        "CONFIRMED" => Verdict::Confirmed,
        "WATCH" => Verdict::Watch,
        "CONTRADICTED" => Verdict::Contradicted,
        "INSUFFICIENT" => Verdict::Insufficient,
        _ => return Err(AppError::Invalid("État inconnu.".to_owned())),
    };
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| {
            let check = store::check_of(conn, &isin, check_id)?;
            let seen = measured(&check, &read_known(conn, &isin)?.reported);
            let day = seen.as_ref().and_then(|seen| Some(seen.values.first()?.0));
            store::review(
                conn,
                check_id,
                verdict,
                day,
                &observation(seen.as_ref()),
                reason.as_deref(),
                now,
            )
        })
        .await
}

/// Erases every version of an instrument; the screen confirms first.
#[tauri::command]
pub async fn conviction_delete(
    state: State<'_, AppState>,
    isin: String,
) -> Result<usize, AppError> {
    state.db.call(move |conn| store::delete(conn, &isin)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::expectations::{Origin, PeriodKind, Stamp};

    fn line(end: &str, known: i64, margin: f64) -> Reported {
        Reported {
            origin: Origin::Manual,
            source: "manuel".into(),
            symbol: "DEMO".into(),
            period_end: end.parse().unwrap(),
            period_kind: PeriodKind::Quarter,
            effective_day: None,
            stamp: Stamp::seen(known),
            published_at: None,
            currency: None,
            basis: Default::default(),
            eps: None,
            revenue: None,
            eps_estimate_history: None,
            revenue_estimate_history: None,
            gross_margin: None,
            operating_margin: Some(margin),
            free_cash_flow: None,
            url: None,
        }
    }

    #[test]
    fn a_corrected_result_replaces_the_first_one() {
        let reported = [
            line("2026-09-30", 100, 14.0),
            line("2026-09-30", 200, 16.0),
            line("2026-06-30", 50, 13.0),
        ];
        let values: Vec<f64> = published(&reported, Metric::OperatingMargin)
            .iter()
            .map(|one| one.value)
            .collect();
        assert_eq!(values, [13.0, 16.0]);
        let check = Check {
            metric: Some(Metric::OperatingMargin),
            threshold: Some(15.0),
            direction: Some(Direction::Below),
            periods: Some(2),
            ..Default::default()
        };
        let seen = measured(&check, &reported).unwrap();
        assert_eq!(seen.state, Verdict::Confirmed);
        assert_eq!(
            observation(Some(&seen)),
            "Période close le 30/09/2026 : 16 ; Période close le 30/06/2026 : 13"
        );
        // A check without a measure is judged by the user alone.
        assert_eq!(measured(&Check::default(), &reported), None);
    }
}
