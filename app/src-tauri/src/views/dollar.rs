//! « Le dollar, sur un an » of the Bilan: what the exchange rate alone did, in euros, to the
//! American shares held today.

use std::collections::BTreeMap;

use chrono::{Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::db::repo::{self, Whose};
use crate::domain::closes::close_at;
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::YAHOO;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::fiche;

/// Dollars for one euro.
const PAIR: &str = "EURUSD=X";

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dollar {
    /// Euros won (or lost) by the rate alone, on what is held today.
    effect: f64,
    rate_now: f64,
    rate_then: f64,
}

/// What `value` euros of dollar assets would have been worth at the rate of a year before,
/// taken from what they are worth now.
fn build(value: f64, rates: &BTreeMap<NaiveDate, f64>) -> Option<Dollar> {
    let (&last, &rate_now) = rates.iter().next_back()?;
    let rate_then = close_at(rates, last.checked_sub_months(Months::new(12))?)?;
    (value > 0.0 && rate_then > 0.0).then(|| Dollar {
        effect: value * (1.0 - rate_now / rate_then),
        rate_now,
        rate_then,
    })
}

/// The worth today of the American shares of `scope`, in euros.
pub(crate) fn american(
    conn: &Connection,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
) -> Result<f64, AppError> {
    let mut value = 0.0;
    for row in repo::held(conn, whose)? {
        if (scope != "ALL" && row.account_kind != scope) || !row.isin.starts_with("US") {
            continue;
        }
        if repo::instrument_get(conn, &row.isin)?.is_none_or(|found| found.kind != "STOCK") {
            continue;
        }
        let price = match prices.get(&row.isin) {
            Some(live) => Some(live.price),
            None => conn
                .query_row(
                    "SELECT close FROM tr_daily_close WHERE isin = ?1 ORDER BY day DESC LIMIT 1",
                    [&row.isin],
                    |found| found.get(0),
                )
                .optional()?,
        };
        value += price.map_or(0.0, |price| price * row.qty);
    }
    Ok(value)
}

/// `None` without an American share, or without the rates.
#[tauri::command]
pub async fn dollar_effect(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
) -> Result<Option<Dollar>, AppError> {
    let whose = Whose::Of(connection);
    let prices = state.prices.clone();
    let value = state
        .db
        .call(move |conn| american(conn, &whose, &prices, &scope))
        .await?;
    if value <= 0.0 {
        return Ok(None);
    }
    // Without an answer, the rates already kept serve.
    let refreshed = state.market.refresh(YAHOO, PAIR, Interval::D1, false).await;
    let candles = state.market.cached(YAHOO, PAIR, Interval::D1).await?;
    if candles.is_empty() {
        refreshed?;
    }
    Ok(dollar_from(value, &candles))
}

/// The figures from the rates kept in `candles`.
pub(crate) fn dollar_from(value: f64, candles: &[Candle]) -> Option<Dollar> {
    build(value, &fiche::daily_closes(candles))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weaker_dollar_costs_euros() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        // 1.00 $ for one euro a year ago, 1.25 $ now: the same dollars buy a fifth less.
        let rates = BTreeMap::from([(day("2025-12-12"), 1.0), (day("2026-12-14"), 1.25)]);
        let found = build(800.0, &rates).unwrap();
        assert!((found.effect + 200.0).abs() < 1e-9);
        assert_eq!((found.rate_then, found.rate_now), (1.0, 1.25));
        // Without a rate a year old, nothing is said.
        assert_eq!(
            build(800.0, &BTreeMap::from([(day("2026-12-14"), 1.2)])),
            None
        );
        assert_eq!(build(0.0, &rates), None);
    }
}
