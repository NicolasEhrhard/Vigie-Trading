//! Results and dividends of an instrument: `chart_events` (PLAN-4 § 5.3).

use std::collections::BTreeMap;
use std::sync::PoisonError;

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use tauri::{AppHandle, Manager, State};

use crate::db::{repo, Db};
use crate::domain::earnings::{self, ChartEvents};
use crate::error::AppError;
use crate::events;
use crate::market::candles::Interval;
use crate::market::{fundamentals, Market, YAHOO};
use crate::state::AppState;
use crate::tr::models::StockDetails;
use crate::tr::topics;
use crate::views::fiche::{self, DETAILS_MAX_AGE, STOCK_DETAILS};

/// The events of an instrument, read from the cache only.
async fn read_events(
    db: &Db,
    market: &Market,
    isin: &str,
    today: NaiveDate,
) -> Result<ChartEvents, AppError> {
    let key = isin.to_owned();
    let (kind, details, yahoo) = db
        .call(move |conn| {
            let kind = repo::instrument_get(conn, &key)?.map(|row| row.kind);
            let details = repo::document_get(conn, &key, STOCK_DETAILS)?;
            let yahoo = repo::market_document(conn, &key, YAHOO, fundamentals::EARNINGS)?;
            Ok((kind, details, yahoo))
        })
        .await?;
    if kind.as_deref() == Some("CRYPTO") {
        return Ok(ChartEvents::default());
    }
    let details: StockDetails = details
        .and_then(|(json, _)| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let yahoo = yahoo
        .filter(|_| kind.as_deref() == Some("STOCK"))
        .map(|(_, json, _)| json);
    let mut closes = match fiche::chart_series(db, isin).await? {
        Some(series) => fiche::daily_closes(
            &market
                .cached(&series.source, &series.symbol, Interval::D1)
                .await?,
        ),
        None => BTreeMap::new(),
    };
    // The candle of today is not a close yet.
    closes.split_off(&today);
    Ok(earnings::chart_events(
        &details,
        yahoo.as_deref(),
        &closes,
        today,
    ))
}

#[tauri::command]
pub async fn chart_events(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<ChartEvents, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let events = read_events(&state.db, &state.market, &isin, today).await?;
    update_in_background(&app, isin, true);
    Ok(events)
}

/// Asks again for what is old about an instrument, and tells the screen when it changed.
/// `with_dates` also reads the detailed sheet of Trade Republic, which gives the dates.
pub(crate) fn update_in_background(app: &AppHandle, isin: String, with_dates: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut changed = with_dates && update_dates(&state, &isin).await;
        match state.market.update_fundamentals(&isin).await {
            Ok(updated) => changed |= updated,
            Err(error) => {
                state
                    .errors
                    .record_error("APP", "chart_events", &error.to_string())
                    .await;
            }
        }
        if changed {
            events::events_updated(&app, isin);
        }
    });
}

/// Reads the detailed sheet of a company again when it is older than a day.
pub(crate) async fn update_dates(state: &AppState, isin: &str) -> bool {
    let key = isin.to_owned();
    let old = state
        .db
        .call(move |conn| {
            let company = repo::instrument_get(conn, &key)?.is_some_and(|row| row.kind == "STOCK");
            let read_at = repo::document_get(conn, &key, STOCK_DETAILS)?.map(|(_, at)| at);
            let now = Utc::now().timestamp();
            Ok(company && read_at.is_none_or(|at| now - at > DETAILS_MAX_AGE))
        })
        .await
        .unwrap_or(false);
    if !old {
        return false;
    }
    let Ok(channel) = state.channel() else {
        return false;
    };
    // Apart from the key of the sheet, whose news would otherwise be skipped.
    let running = format!("events:{isin}");
    let inserted = state
        .sheet_refreshing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(running.clone());
    if !inserted {
        return false;
    }
    let mut changed = false;
    // A refusal is recorded by the channel.
    if let Ok(answer) = topics::stock_details(&channel, isin).await {
        changed = fiche::save_answer(state, isin, STOCK_DETAILS, answer).await;
    }
    state
        .sheet_refreshing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&running);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::SourceRow;
    use crate::error::ErrorLog;
    use crate::market::candles::Candle;

    const ISIN: &str = "US88160R1014";

    #[tokio::test]
    async fn gives_the_results_of_the_samples_loaded_in_a_database() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let at = |day: &str| {
            chrono::DateTime::parse_from_rfc3339(&format!("{day}T20:00:00Z"))
                .unwrap()
                .timestamp()
        };
        let candles: Vec<Candle> = [("2026-10-20", 200.0), ("2026-10-22", 190.0)]
            .into_iter()
            .map(|(day, c)| Candle {
                t: at(day),
                o: c,
                h: c,
                l: c,
                c,
                v: 0.0,
            })
            .collect();
        db.call(move |conn| {
            repo::instrument_seed(conn, ISIN, "Tesla", "STOCK")?;
            repo::sources_replace(
                conn,
                ISIN,
                &[SourceRow {
                    source: YAHOO.into(),
                    symbol: "TSLA".into(),
                    exch_code: Some("US".into()),
                    label: "Bourses américaines".into(),
                    currency: Some("USD".into()),
                    rank: 0,
                }],
            )?;
            repo::candles_store(conn, YAHOO, "TSLA", "1d", None, &candles, None, 1)?;
            repo::document_save(
                conn,
                ISIN,
                STOCK_DETAILS,
                include_str!("../../../docs/tr-samples/stockDetails-us.json"),
                1,
            )?;
            repo::market_document_save(
                conn,
                YAHOO,
                "TSLA",
                fundamentals::EARNINGS,
                include_str!("../../../docs/yahoo-samples/quoteSummary-TSLA.json"),
                1,
            )
        })
        .await
        .unwrap();
        let market = Market::new(db.clone(), ErrorLog::new(db.clone(), || {})).unwrap();
        let today = "2026-12-03".parse().unwrap();

        let events = read_events(&db, &market, ISIN, today).await.unwrap();

        let figured: Vec<_> = events
            .earnings
            .iter()
            .filter(|event| event.eps.is_some())
            .collect();
        assert_eq!(figured.len(), 4);
        assert!(figured
            .iter()
            .all(|event| event.eps_estimate.is_some() && event.eps_surprise_pct.is_some()));
        let third = figured[3];
        assert_eq!(third.day.to_string(), "2026-10-21");
        assert!((third.reaction_pct.unwrap() + 5.0).abs() < 1e-9);
        // What the screen receives.
        let sent = serde_json::to_value(&events).unwrap();
        assert!(sent["earnings"][0]["day"].is_string());
        let last = serde_json::to_value(third).unwrap();
        for name in ["epsEstimate", "epsSurprisePct", "periodEnd", "reactionPct"] {
            assert!(!last[name].is_null(), "{name}");
        }

        // Nothing for a crypto-currency.
        db.call(|conn| repo::instrument_seed(conn, "XF000BTC0017", "Bitcoin", "CRYPTO"))
            .await
            .unwrap();
        let none = read_events(&db, &market, "XF000BTC0017", today)
            .await
            .unwrap();
        assert_eq!(none, ChartEvents::default());
    }
}
