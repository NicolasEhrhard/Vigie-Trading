//! Exchange prices (§ 4.3). Always `period1`/`period2`, never `range`.

use std::time::Duration;

use serde::Deserialize;
use tokio::time::{sleep, Instant};

use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::{Market, YAHOO};
use crate::tr::USER_AGENT;

const BASE: &str = "https://query1.finance.yahoo.com/v8/finance/chart";
const TOPIC: &str = "chart";
const PAUSE: Duration = Duration::from_millis(300);
const DAY: i64 = 86_400;
/// One minute candles are only served a week at a time.
const MINUTE_SLICE: i64 = 7 * DAY;

#[derive(Deserialize)]
struct Answer {
    chart: Chart,
}

#[derive(Deserialize)]
struct Chart {
    result: Option<Vec<Series>>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Series {
    meta: Meta,
    #[serde(default)]
    timestamp: Vec<i64>,
    indicators: Indicators,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    currency: Option<String>,
    exchange_name: Option<String>,
}

#[derive(Deserialize)]
struct Indicators {
    quote: Vec<Quote>,
}

#[derive(Deserialize, Default)]
struct Quote {
    #[serde(default)]
    open: Vec<Option<f64>>,
    #[serde(default)]
    high: Vec<Option<f64>>,
    #[serde(default)]
    low: Vec<Option<f64>>,
    #[serde(default)]
    close: Vec<Option<f64>>,
    #[serde(default)]
    volume: Vec<Option<f64>>,
}

#[derive(Debug)]
pub struct History {
    pub candles: Vec<Candle>,
    pub currency: Option<String>,
    pub exchange_name: Option<String>,
}

/// Why a history could not be read.
#[derive(Debug)]
pub enum Failure {
    /// Yahoo answered that it has nothing for this symbol or period.
    Refused(String),
    /// Nothing can be concluded: network or server trouble, unreadable answer.
    Unavailable(String),
}

impl From<Failure> for AppError {
    fn from(failure: Failure) -> Self {
        let (Failure::Refused(message) | Failure::Unavailable(message)) = failure;
        AppError::Market {
            r#source: YAHOO.into(),
            message,
        }
    }
}

fn parse(body: &str) -> Result<History, Failure> {
    let answer: Answer = serde_json::from_str(body)
        .map_err(|error| Failure::Unavailable(format!("Réponse inattendue : {error}")))?;
    if let Some(error) = answer.chart.error {
        return Err(Failure::Refused(error.to_string()));
    }
    let series = answer
        .chart
        .result
        .and_then(|result| result.into_iter().next())
        .ok_or_else(|| Failure::Unavailable("Champ attendu manquant : result".into()))?;
    let quote = series
        .indicators
        .quote
        .into_iter()
        .next()
        .unwrap_or_default();
    let at = |values: &[Option<f64>], index: usize| values.get(index).copied().flatten();
    let candles = series
        .timestamp
        .iter()
        .enumerate()
        .filter_map(|(index, &t)| {
            let c = at(&quote.close, index)?;
            Some(Candle {
                t,
                o: at(&quote.open, index).unwrap_or(c),
                h: at(&quote.high, index).unwrap_or(c),
                l: at(&quote.low, index).unwrap_or(c),
                c,
                v: at(&quote.volume, index).unwrap_or(0.0),
            })
        })
        .collect();
    Ok(History {
        candles,
        currency: series.meta.currency,
        exchange_name: series.meta.exchange_name,
    })
}

/// Periods to ask for, oldest first.
fn slices(interval: Interval, from: i64, to: i64) -> Vec<(i64, i64)> {
    if interval != Interval::M1 {
        return vec![(from, to)];
    }
    let mut result = Vec::new();
    let mut start = from;
    while start < to {
        let end = (start + MINUTE_SLICE).min(to);
        result.push((start, end));
        start = end;
    }
    result
}

impl Market {
    /// Candles between two unix times.
    pub async fn yahoo_history(
        &self,
        symbol: &str,
        interval: Interval,
        from: i64,
        to: i64,
    ) -> Result<History, Failure> {
        let mut history = History {
            candles: Vec::new(),
            currency: None,
            exchange_name: None,
        };
        for (start, end) in slices(interval, from, to) {
            let part = self.yahoo_slice(symbol, interval, start, end).await?;
            history.currency = part.currency.or(history.currency);
            history.exchange_name = part.exchange_name.or(history.exchange_name);
            history.candles.extend(part.candles);
        }
        history.candles.sort_by_key(|candle| candle.t);
        history.candles.dedup_by_key(|candle| candle.t);
        Ok(history)
    }

    async fn yahoo_slice(
        &self,
        symbol: &str,
        interval: Interval,
        from: i64,
        to: i64,
    ) -> Result<History, Failure> {
        {
            let mut last = self.yahoo_last.lock().await;
            if let Some(at) = *last {
                sleep(PAUSE.saturating_sub(at.elapsed())).await;
            }
            *last = Some(Instant::now());
        }
        let url = format!(
            "{BASE}/{}?period1={from}&period2={to}&interval={}",
            urlencoding::encode(symbol),
            interval.as_str()
        );
        let request = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT);
        let response = self
            .send(YAHOO, TOPIC, request)
            .await
            .map_err(|error| Failure::Unavailable(error.to_string()))?;
        // A failing status was recorded by `send`.
        if response.status == 429 || response.status >= 500 {
            return Err(Failure::Unavailable(format!("HTTP {}", response.status)));
        }
        if response.status >= 400 {
            return Err(Failure::Refused(format!("HTTP {}", response.status)));
        }
        match parse(&response.body) {
            Ok(history) => Ok(history),
            Err(failure) => {
                let (Failure::Refused(message) | Failure::Unavailable(message)) = &failure;
                let message = format!("{symbol} : {message}");
                self.errors.record_error(YAHOO, TOPIC, &message).await;
                Err(failure)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_points_without_a_close() {
        let body = r#"{"chart":{"error":null,"result":[{
            "meta":{"currency":"EUR","exchangeName":"PAR"},
            "timestamp":[1,2],
            "indicators":{"quote":[{"open":[null,2.0],"high":[null,3.0],"low":[null,1.0],
                                    "close":[null,2.5],"volume":[null,10]}]}}]}}"#;
        let history = parse(body).unwrap();
        assert_eq!(history.candles.len(), 1);
        assert_eq!(history.candles[0].c, 2.5);
        assert_eq!(history.currency.as_deref(), Some("EUR"));
    }

    #[test]
    fn reports_the_error_of_the_chart() {
        let body = r#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#;
        assert!(matches!(parse(body), Err(Failure::Refused(_))));
        assert!(matches!(parse("<html>"), Err(Failure::Unavailable(_))));
    }

    #[test]
    fn asks_for_minutes_a_week_at_a_time() {
        let parts = slices(Interval::M1, 0, 30 * DAY);
        assert_eq!(parts.len(), 5);
        assert!(parts.iter().all(|(from, to)| to - from <= MINUTE_SLICE));
        assert_eq!(slices(Interval::D1, 0, 30 * DAY).len(), 1);
    }

    #[tokio::test]
    #[ignore = "uses the network"]
    async fn reads_five_days_of_total_energies() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = crate::db::Db::open_in_memory().unwrap();
        let errors = crate::error::ErrorLog::new(db.clone(), || {});
        let market = Market::new(db, errors).unwrap();
        let now = chrono::Utc::now().timestamp();
        let history = market
            .yahoo_history("TTE.PA", Interval::D1, now - 5 * DAY, now)
            .await
            .unwrap();
        assert!(!history.candles.is_empty());
        assert_eq!(history.currency.as_deref(), Some("EUR"));
    }
}
