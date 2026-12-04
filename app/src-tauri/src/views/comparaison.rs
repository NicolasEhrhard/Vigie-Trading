//! The comparison line of the main chart: one of the indices of the Bilan, or any instrument
//! found by the search.

use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::db::repo;
use crate::error::AppError;
use crate::market::candles::{self, Candle, Interval};
use crate::market::{Market, YAHOO};
use crate::state::AppState;
use crate::sync;
use crate::views::bilan::BENCHMARKS;
use crate::views::fiche::series_of;

const WEEKLY_UNIT: &str = "1w";
/// The three indices are asked in euros (PLAN-2 § 4.2).
const INDEX_CURRENCY: &str = "EUR";
const NO_PRICES: &str = "Aucun cours n'a été trouvé pour cette comparaison.";

#[derive(Debug, Serialize)]
pub struct CompareData {
    /// What the prices come from, so that the screen knows a chart compared with itself.
    source: String,
    symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
    candles: Vec<Candle>,
}

#[derive(Debug, Clone, PartialEq)]
struct Series {
    source: String,
    symbol: String,
    currency: Option<String>,
}

fn index_series(target: &str) -> Option<Series> {
    BENCHMARKS
        .iter()
        .find(|(key, _, _)| *key == target)
        .map(|(_, _, symbol)| Series {
            source: YAHOO.into(),
            symbol: (*symbol).into(),
            currency: Some(INDEX_CURRENCY.into()),
        })
}

/// The exchange chosen for the instrument, else its main one.
fn instrument_series(conn: &Connection, isin: &str) -> Result<Option<Series>, AppError> {
    Ok(series_of(conn, isin)?.map(|series| Series {
        source: series.source,
        symbol: series.symbol,
        currency: series.currency,
    }))
}

/// Reads the sheet of an instrument never opened and searches its exchanges, without
/// making it the instrument on screen.
async fn find_instrument(state: &AppState, isin: &str) -> Result<Option<Series>, AppError> {
    let key = isin.to_owned();
    let (known, series) = state
        .db
        .call(move |conn| {
            let known = repo::instrument_get(conn, &key)?.is_some_and(|row| row.updated_at != 0);
            Ok((known, instrument_series(conn, &key)?))
        })
        .await?;
    if series.is_some() {
        return Ok(series);
    }
    if !known {
        if let Ok(channel) = state.channel() {
            if let Err(AppError::Invalid(message)) =
                sync::read_sheet(&channel, &state.db, isin).await
            {
                state
                    .errors
                    .record_error("TRADE_REPUBLIC", "instrument", &message)
                    .await;
            }
        }
    }
    // A failure is recorded by the call.
    let _ = state.market.resolve(&[isin.to_owned()]).await;
    let key = isin.to_owned();
    state
        .db
        .call(move |conn| instrument_series(conn, &key))
        .await
}

/// Completes the cache when it is old enough, then reads it.
async fn read(
    market: &Market,
    series: Series,
    interval: Interval,
    weekly: bool,
) -> Result<CompareData, AppError> {
    // A failure is recorded by the request; an older cache can still answer.
    let refreshed = market
        .refresh(&series.source, &series.symbol, interval, false)
        .await;
    let stored = market
        .cached(&series.source, &series.symbol, interval)
        .await?;
    if stored.is_empty() {
        return Err(refreshed
            .err()
            .unwrap_or_else(|| AppError::Invalid(NO_PRICES.into())));
    }
    Ok(CompareData {
        source: series.source,
        symbol: series.symbol,
        currency: series.currency,
        candles: if weekly {
            candles::weekly(&stored)
        } else {
            stored
        },
    })
}

/// `target` is the key of an index, else an ISIN.
#[tauri::command]
pub async fn compare_data(
    state: State<'_, AppState>,
    target: String,
    unit: String,
) -> Result<CompareData, AppError> {
    let weekly = unit == WEEKLY_UNIT;
    let interval = if weekly {
        Interval::D1
    } else {
        Interval::parse(&unit).ok_or_else(|| AppError::Invalid(format!("unknown unit: {unit}")))?
    };
    let series = match index_series(&target) {
        Some(series) => series,
        None => find_instrument(&state, &target)
            .await?
            .ok_or_else(|| AppError::Invalid(NO_PRICES.into()))?,
    };
    read(&state.market, series, interval, weekly).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::SourceRow;
    use crate::db::Db;

    fn source(symbol: &str, rank: i64, currency: Option<&str>) -> SourceRow {
        SourceRow {
            source: YAHOO.into(),
            symbol: symbol.into(),
            exch_code: None,
            label: symbol.into(),
            currency: currency.map(str::to_owned),
            rank,
        }
    }

    #[test]
    fn knows_the_indices_by_their_key() {
        let world = index_series("MSCI_WORLD").unwrap();
        assert_eq!(
            (world.symbol.as_str(), world.source.as_str()),
            ("EUNL.DE", YAHOO)
        );
        assert_eq!(index_series("CAC40").unwrap().symbol, "^FCHI");
        assert!(index_series("US0378331005").is_none());
    }

    #[tokio::test]
    async fn takes_the_chosen_exchange_of_an_instrument() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let isin = "US0378331005";
            assert!(instrument_series(conn, isin)?.is_none());
            repo::instrument_seed(conn, isin, "Apple", "STOCK")?;
            repo::sources_replace(
                conn,
                isin,
                &[
                    source("APC.DE", 0, Some("EUR")),
                    source("AAPL", 1, Some("USD")),
                ],
            )?;
            assert_eq!(instrument_series(conn, isin)?.unwrap().symbol, "APC.DE");
            repo::chart_choice_set(conn, isin, YAHOO, "AAPL")?;
            let chosen = instrument_series(conn, isin)?.unwrap();
            assert_eq!(chosen.symbol, "AAPL");
            assert_eq!(chosen.currency.as_deref(), Some("USD"));
            Ok(())
        })
        .await
        .unwrap();
    }
}
