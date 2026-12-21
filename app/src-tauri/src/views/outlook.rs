//! « Scénarios à 12 mois » of the sheet: read from the cache, computed, nothing kept.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rusqlite::OptionalExtension;
use serde::Serialize;
use tauri::State;

use crate::db::repo::{self, Whose};
use crate::domain::outlook::{self, Case};
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::state::AppState;
use crate::tr::models::StockDetails;
use crate::views::fiche::{self, STOCK_DETAILS};

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cases {
    low: Case,
    mid: Case,
    high: Case,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FromPast {
    #[serde(flatten)]
    cases: Cases,
    /// Out of ten past years of the price, how many ended lower.
    down_in_ten: u32,
    years: u32,
}

#[derive(Debug, Serialize)]
pub struct FromAnalysts {
    #[serde(flatten)]
    cases: Cases,
    count: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outlook {
    currency: String,
    price: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    past: Option<FromPast>,
    #[serde(skip_serializing_if = "Option::is_none")]
    analysts: Option<FromAnalysts>,
}

/// What Trade Republic says now, in euros, and what of it is held.
struct Line {
    price: Option<f64>,
    qty: f64,
    details: StockDetails,
}

/// `closes` are those of the chosen exchange, in `currency`. With a price in euros from
/// Trade Republic everything is told in euros; the past moves are percentages.
fn build(closes: &BTreeMap<NaiveDate, f64>, currency: String, line: Line) -> Option<Outlook> {
    let (price, currency) = match line.price {
        Some(price) => (price, "EUR".to_owned()),
        None => (*closes.values().next_back()?, currency),
    };
    let value = (line.qty > 0.0 && currency == "EUR").then_some(line.qty * price);
    let past = outlook::past(closes).map(|past| FromPast {
        cases: Cases {
            low: Case::moved(price, past.low, value),
            mid: Case::moved(price, past.mid, value),
            high: Case::moved(price, past.high, value),
        },
        down_in_ten: (past.down_share * 10.0).round() as u32,
        years: past.years,
    });
    // Trade Republic gives the targets in euros: they only compare with a price in euros.
    let analysts = fiche::analysts(&line.details)
        .filter(|_| currency == "EUR")
        .and_then(|found| {
            let toward = |target: f64| Case::moved(price, (target / price - 1.0) * 100.0, value);
            Some(FromAnalysts {
                cases: Cases {
                    low: toward(found.target_low?),
                    mid: toward(found.target_avg?),
                    high: toward(found.target_high?),
                },
                count: found.buy + found.hold + found.sell,
            })
        });
    Some(Outlook {
        currency,
        price,
        past,
        analysts,
    })
}

#[tauri::command]
pub async fn outlook_get(
    state: State<'_, AppState>,
    connection: String,
    isin: String,
) -> Result<Option<Outlook>, AppError> {
    let whose = Whose::Of(connection);
    let series = fiche::chart_series(&state.db, &isin).await?;
    let (closes, currency) = match series {
        Some(series) => {
            let candles = state
                .market
                .cached(&series.source, &series.symbol, Interval::D1)
                .await?;
            let (source, symbol) = (series.source.clone(), series.symbol.clone());
            let currency = state
                .db
                .call(move |conn| repo::source_currency(conn, &source, &symbol))
                .await?;
            // Binance pairs are quoted in euros.
            (
                fiche::daily_closes(&candles),
                currency.unwrap_or_else(|| "EUR".into()),
            )
        }
        None => (BTreeMap::new(), "EUR".to_owned()),
    };
    let live = state.prices.get(&isin).map(|live| live.price);
    let key = isin.clone();
    let line = state
        .db
        .call(move |conn| {
            let close: Option<f64> = conn
                .query_row(
                    "SELECT close FROM tr_daily_close WHERE isin = ?1 ORDER BY day DESC LIMIT 1",
                    [&key],
                    |row| row.get(0),
                )
                .optional()?;
            let qty = repo::held(conn, &whose)?
                .iter()
                .filter(|row| row.isin == key)
                .map(|row| row.qty)
                .sum();
            let details = repo::document_get(conn, &key, STOCK_DETAILS)?
                .and_then(|(json, _)| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            Ok(Line {
                price: live.or(close),
                qty,
                details,
            })
        })
        .await?;
    Ok(build(&closes, currency, line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Days;

    fn details() -> StockDetails {
        serde_json::from_value(serde_json::json!({
            "analystRating": {
                "recommendations": { "buy": 3, "hold": 1 },
                "targetPrice": { "low": 40, "average": 55, "high": 70 }
            }
        }))
        .unwrap()
    }

    #[test]
    fn tells_both_views_in_euros_with_the_effect_on_the_line() {
        let start: NaiveDate = "2020-01-01".parse().unwrap();
        let closes: BTreeMap<NaiveDate, f64> = (0..1_500)
            .map(|day| (start.checked_add_days(Days::new(day)).unwrap(), 100.0))
            .collect();
        let line = Line {
            price: Some(50.0),
            qty: 4.0,
            details: details(),
        };
        let found = build(&closes, "USD".into(), line).unwrap();
        assert_eq!((found.currency.as_str(), found.price), ("EUR", 50.0));
        let past = found.past.unwrap();
        assert_eq!((past.cases.mid.price, past.down_in_ten), (50.0, 0));
        let analysts = found.analysts.unwrap();
        assert_eq!(analysts.count, 4);
        assert!((analysts.cases.low.change_pct + 20.0).abs() < 1e-9);
        assert!((analysts.cases.high.gain.unwrap() - 80.0).abs() < 1e-9);
    }

    #[test]
    fn keeps_the_currency_of_the_exchange_without_a_price_in_euros() {
        let closes = BTreeMap::from([("2026-12-11".parse().unwrap(), 92.5)]);
        let line = Line {
            price: None,
            qty: 2.0,
            details: details(),
        };
        let found = build(&closes, "USD".into(), line).unwrap();
        assert_eq!((found.currency.as_str(), found.price), ("USD", 92.5));
        // Targets are in euros and the past is too short: nothing is made up.
        assert!(found.past.is_none() && found.analysts.is_none());
    }
}
