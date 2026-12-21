//! The projection (PLAN-6 § 5.2, revised): from the value of a scope today, monthly payments,
//! yearly withdrawals and an average rate, what the portfolio would become year by year.
//! Hypotheses of the user only; nothing is saved here and nothing is a forecast.

use std::collections::BTreeMap;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use tauri::State;

use crate::commands::today;
use crate::db::repo::Whose;
use crate::db::Db;
use crate::domain::bilan::{self, paris_day};
use crate::domain::projection::{check_plan, project, Plan, Projection};
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::YAHOO;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::bilan::{check_scope_set, read_everything, scope_curve, BENCHMARKS};

#[tauri::command]
pub async fn projection_run(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    plan: Plan,
) -> Result<Projection, AppError> {
    let whose = Whose::Of(connection);
    projection_at(&state.db, &whose, &state.prices, &scope, &plan, today()).await
}

pub(crate) async fn projection_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    plan: &Plan,
    day: NaiveDate,
) -> Result<Projection, AppError> {
    check_scope_set(scope)?;
    check_plan(plan, day).map_err(AppError::Invalid)?;
    let (entries, _) = db
        .call({
            let whose = whose.clone();
            move |conn| read_everything(conn, &whose, day)
        })
        .await?;
    let (_, value, _) = scope_curve(&entries, prices, scope, day);
    Ok(project(value, plan, day))
}

// ---- Past averages the rate can be taken from ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastRate {
    /// In percent per year.
    rate: f64,
    from: NaiveDate,
    to: NaiveDate,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastRates {
    #[serde(skip_serializing_if = "Option::is_none")]
    portfolio: Option<PastRate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    portfolio_note: Option<&'static str>,
    passive: Vec<PastRate>,
}

fn yearly(first: f64, last: f64, from: NaiveDate, to: NaiveDate) -> Option<f64> {
    let span = (to - from).num_days() as f64 / 365.25;
    (first > 0.0 && span >= 1.0).then(|| ((last / first).powf(1.0 / span) - 1.0) * 100.0)
}

/// The yearly rate of `closes` over the last `years`, when they reach that far back.
fn index_rate(
    closes: &BTreeMap<NaiveDate, f64>,
    years: u32,
) -> Option<(f64, NaiveDate, NaiveDate)> {
    let (&last_day, &last) = closes.iter().next_back()?;
    let wanted = last_day.checked_sub_months(chrono::Months::new(years * 12))?;
    let (&first_day, &first) = closes.range(wanted..).next()?;
    // A series that starts later than wanted would shorten the period in silence.
    if (first_day - wanted).num_days() > 10 {
        return None;
    }
    Some((
        yearly(first, last, first_day, last_day)?,
        first_day,
        last_day,
    ))
}

/// The yearly rate of the whole series.
fn whole_rate(closes: &BTreeMap<NaiveDate, f64>) -> Option<(f64, NaiveDate, NaiveDate)> {
    let (&first_day, &first) = closes.iter().next()?;
    let (&last_day, &last) = closes.iter().next_back()?;
    Some((
        yearly(first, last, first_day, last_day)?,
        first_day,
        last_day,
    ))
}

#[tauri::command]
pub async fn past_rates(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
) -> Result<PastRates, AppError> {
    let whose = Whose::Of(connection);
    // Only what is already on this computer: no request is made here.
    let (_, _, symbol) = BENCHMARKS[0];
    let candles = state
        .market
        .cached(YAHOO, symbol, Interval::D1)
        .await
        .unwrap_or_default();
    past_rates_at(
        &state.db,
        &whose,
        &state.prices,
        &scope,
        &candles,
        today(),
        Utc::now().timestamp(),
    )
    .await
}

pub(crate) async fn past_rates_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    candles: &[Candle],
    day: NaiveDate,
    now: i64,
) -> Result<PastRates, AppError> {
    check_scope_set(scope)?;
    let (entries, _) = db
        .call({
            let whose = whose.clone();
            move |conn| read_everything(conn, &whose, day)
        })
        .await?;
    let (_, total, holdings) = scope_curve(&entries, prices, scope, day);
    let annual = bilan::annual_return(&holdings, now, total);
    let first = holdings
        .iter()
        .flat_map(|holding| &holding.movements)
        .map(|movement| movement.ts)
        .min()
        .and_then(paris_day);
    let portfolio = annual.rate.zip(first).map(|(rate, from)| PastRate {
        rate,
        from,
        to: day,
        label: "Mon portefeuille".into(),
    });
    let (_, label, _) = BENCHMARKS[0];
    let closes: BTreeMap<NaiveDate, f64> = candles
        .iter()
        .filter_map(|candle| Some((paris_day(candle.t)?, candle.c)))
        .collect();
    let mut passive: Vec<PastRate> = [10, 20]
        .into_iter()
        .filter_map(|years| {
            let (rate, from, to) = index_rate(&closes, years)?;
            Some(PastRate {
                rate,
                from,
                to,
                label: format!("{label}, {years} ans"),
            })
        })
        .collect();
    if let Some((rate, from, to)) = whole_rate(&closes) {
        if passive.iter().all(|found| found.from != from) {
            passive.push(PastRate {
                rate,
                from,
                to,
                label: format!("{label}, depuis {}", from.format("%Y")),
            });
        }
    }
    Ok(PastRates {
        portfolio,
        portfolio_note: annual.note,
        passive,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_of_an_index_needs_the_whole_period() {
        let start: NaiveDate = "2016-12-15".parse().unwrap();
        let mut closes = BTreeMap::new();
        closes.insert(start, 100.0);
        closes.insert("2026-12-15".parse().unwrap(), 200.0);
        let (rate, _, _) = index_rate(&closes, 10).unwrap();
        assert!((rate - 7.177).abs() < 0.01, "{rate}");
        assert!(index_rate(&closes, 20).is_none());
        assert!((whole_rate(&closes).unwrap().0 - rate).abs() < 1e-9);
        closes.remove(&start);
        closes.insert("2018-01-01".parse().unwrap(), 100.0);
        assert!(index_rate(&closes, 10).is_none());
    }
}
