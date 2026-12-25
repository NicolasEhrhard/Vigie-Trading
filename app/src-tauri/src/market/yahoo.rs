//! Exchange prices (§ 4.3), always with `period1`/`period2`, never `range`; results and
//! funds (PLAN-4 § 4.1), which need a cookie and a token.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tokio::time::{sleep, Instant};

use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::{Market, YAHOO};
use crate::tr::USER_AGENT;

const BASE: &str = "https://query1.finance.yahoo.com/v8/finance/chart";
/// Answers 404, and gives the cookie that goes with the token.
const CONSENT: &str = "https://fc.yahoo.com";
const CRUMB: &str = "https://query1.finance.yahoo.com/v1/test/getcrumb";
const SUMMARY: &str = "https://query2.finance.yahoo.com/v10/finance/quoteSummary";
/// The search by criteria: the figures of 250 companies in one answer.
const SCREENER: &str = "https://query2.finance.yahoo.com/v1/finance/screener";
/// The search by name, symbol or ISIN: it knows funds that no exchange lists.
const SEARCH: &str = "https://query1.finance.yahoo.com/v1/finance/search";
const SERIES: &str =
    "https://query2.finance.yahoo.com/ws/fundamentals-timeseries/v1/finance/timeseries";
const SERIES_TYPES: &str = "quarterlyDilutedEPS,quarterlyTotalRevenue";
const SERIES_YEARS: i64 = 5;
const TOPIC: &str = "chart";
const PAUSE: Duration = Duration::from_millis(300);
const DAY: i64 = 86_400;
/// One minute candles are only served a week at a time.
const MINUTE_SLICE: i64 = 7 * DAY;

#[derive(Deserialize)]
struct SearchAnswer {
    #[serde(default)]
    quotes: Vec<SearchQuote>,
}

#[derive(Deserialize)]
struct SearchQuote {
    symbol: Option<String>,
}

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
    #[serde(default)]
    events: Events,
}

#[derive(Deserialize, Default)]
struct Events {
    #[serde(default)]
    splits: HashMap<String, Split>,
}

/// Shares divided (or grouped) at a date: 10 for 1, say.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Split {
    date: i64,
    numerator: f64,
    denominator: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    currency: Option<String>,
    exchange_name: Option<String>,
    regular_market_price: Option<f64>,
    regular_market_time: Option<i64>,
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
    /// The splits of the period, when they were asked for.
    pub splits: Vec<Split>,
    /// The last price of the regular session: `(unix seconds, price)`.
    pub last: Option<(i64, f64)>,
}

impl History {
    /// The closes as they were quoted: Yahoo divides those before a split, while the operations
    /// of that time count the shares of that time. The period has to go to now.
    ///
    /// Yahoo often leaves the last closes empty for hours: the last price ends the list.
    pub fn as_quoted(&self) -> Vec<(i64, f64)> {
        let last = self.last.filter(|(t, price)| {
            *price > 0.0 && self.candles.last().is_none_or(|candle| candle.t < *t)
        });
        self.candles
            .iter()
            .map(|candle| {
                let factor: f64 = self
                    .splits
                    .iter()
                    .filter(|split| split.date > candle.t && split.denominator > 0.0)
                    .map(|split| split.numerator / split.denominator)
                    .product();
                (candle.t, candle.c * factor)
            })
            .chain(last)
            .collect()
    }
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

/// Why results or a fund could not be read.
#[derive(Debug, PartialEq)]
pub enum Denied {
    /// No token can be had, or it is refused.
    Access,
    /// Yahoo has nothing for this symbol.
    Symbol,
    /// Network or server trouble, unreadable answer.
    Unavailable,
}

/// A token is short plain text; anything else is a page saying no.
fn is_token(body: &str) -> bool {
    !body.is_empty() && body.len() < 64 && !body.contains(['<', ' ', '{'])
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
        splits: series.events.splits.into_values().collect(),
        last: series
            .meta
            .regular_market_time
            .zip(series.meta.regular_market_price),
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
            splits: Vec::new(),
            last: None,
        };
        for (start, end) in slices(interval, from, to) {
            let part = self.yahoo_slice(symbol, interval, start, end, "").await?;
            history.currency = part.currency.or(history.currency);
            history.exchange_name = part.exchange_name.or(history.exchange_name);
            history.candles.extend(part.candles);
        }
        history.candles.sort_by_key(|candle| candle.t);
        history.candles.dedup_by_key(|candle| candle.t);
        Ok(history)
    }

    /// The symbols Yahoo gives for an ISIN. They are not checked: their prices must be.
    pub async fn yahoo_symbols(&self, isin: &str) -> Result<Vec<String>, Failure> {
        self.yahoo_pace().await;
        let url = format!(
            "{SEARCH}?q={}&quotesCount=6&newsCount=0",
            urlencoding::encode(isin)
        );
        let request = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT);
        let response = self
            .send(YAHOO, "search", request)
            .await
            .map_err(|error| Failure::Unavailable(error.to_string()))?;
        if response.status == 429 || response.status >= 500 {
            return Err(Failure::Unavailable(format!("HTTP {}", response.status)));
        }
        let answer: SearchAnswer = serde_json::from_str(&response.body)
            .map_err(|_| Failure::Refused(format!("HTTP {}", response.status)))?;
        Ok(answer
            .quotes
            .into_iter()
            .filter_map(|quote| quote.symbol)
            .collect())
    }

    /// Daily candles between two unix times, with the splits.
    pub async fn yahoo_daily(&self, symbol: &str, from: i64, to: i64) -> Result<History, Failure> {
        self.yahoo_slice(symbol, Interval::D1, from, to, "&events=split")
            .await
    }

    /// Waits for the pause between two calls to Yahoo.
    async fn yahoo_pace(&self) {
        let mut last = self.yahoo_last.lock().await;
        if let Some(at) = *last {
            sleep(PAUSE.saturating_sub(at.elapsed())).await;
        }
        *last = Some(Instant::now());
    }

    /// A call with the client that keeps the cookies of Yahoo. Only a call without answer
    /// is recorded; the address, which may hold the token, never is.
    async fn yahoo_call(&self, topic: &str, url: &str) -> Result<(u16, String), Denied> {
        self.yahoo_send(topic, self.yahoo_http.get(url)).await
    }

    async fn yahoo_send(
        &self,
        topic: &str,
        request: reqwest::RequestBuilder,
    ) -> Result<(u16, String), Denied> {
        self.yahoo_pace().await;
        let request = request.header(reqwest::header::USER_AGENT, USER_AGENT);
        let response = self
            .fetch(YAHOO, topic, request)
            .await
            .map_err(|_| Denied::Unavailable)?;
        Ok((response.status, response.body))
    }

    /// The token, kept in memory only.
    async fn yahoo_token(&self, topic: &str) -> Result<String, Denied> {
        let mut token = self.yahoo_crumb.lock().await;
        if let Some(token) = token.as_ref() {
            return Ok(token.clone());
        }
        // Without the cookie the token is refused, and that is what counts.
        let _ = self.yahoo_call(topic, CONSENT).await;
        let (status, body) = self.yahoo_call(topic, CRUMB).await?;
        if status != 200 || !is_token(&body) {
            let message = format!("Jeton refusé (HTTP {status})");
            self.errors.record_error(YAHOO, topic, &message).await;
            return Err(if status == 429 || status >= 500 {
                Denied::Unavailable
            } else {
                Denied::Access
            });
        }
        *token = Some(body.clone());
        Ok(body)
    }

    /// Judges the status of an answer about `symbol` and keeps only what is JSON.
    async fn yahoo_answer(
        &self,
        topic: &str,
        symbol: &str,
        status: u16,
        body: String,
    ) -> Result<String, Denied> {
        let denied = match status {
            200 if serde_json::from_str::<serde_json::Value>(&body).is_ok() => return Ok(body),
            401 | 403 => Denied::Access,
            429 | 500.. => Denied::Unavailable,
            400..=499 => Denied::Symbol,
            _ => Denied::Unavailable,
        };
        // A 404 is how Yahoo says it has nothing for a symbol: not a failure.
        if status != 404 {
            let message = format!("{symbol} : réponse inutilisable (HTTP {status})");
            self.errors.record_error(YAHOO, topic, &message).await;
        }
        Err(denied)
    }

    /// The raw answer of `quoteSummary`. A refused token is asked again once.
    pub async fn yahoo_summary(
        &self,
        symbol: &str,
        modules: &str,
        topic: &str,
    ) -> Result<String, Denied> {
        let mut again = true;
        loop {
            let token = self.yahoo_token(topic).await?;
            let url = format!(
                "{SUMMARY}/{}?modules={modules}&crumb={}",
                urlencoding::encode(symbol),
                urlencoding::encode(&token)
            );
            let (status, body) = self.yahoo_call(topic, &url).await?;
            if matches!(status, 401 | 403) {
                *self.yahoo_crumb.lock().await = None;
                if again {
                    again = false;
                    continue;
                }
            }
            return self.yahoo_answer(topic, symbol, status, body).await;
        }
    }

    /// The raw answer of the search by criteria. A refused token is asked again once.
    pub async fn yahoo_screen(
        &self,
        place: &str,
        body: &serde_json::Value,
        topic: &str,
    ) -> Result<String, Denied> {
        let mut again = true;
        loop {
            let token = self.yahoo_token(topic).await?;
            let url = format!(
                "{SCREENER}?crumb={}&lang=en-US&region=US&formatted=false&useRecordsResponse=true",
                urlencoding::encode(&token)
            );
            let request = self.yahoo_http.post(url).json(body);
            let (status, answer) = self.yahoo_send(topic, request).await?;
            if matches!(status, 401 | 403) {
                *self.yahoo_crumb.lock().await = None;
                if again {
                    again = false;
                    continue;
                }
            }
            return self.yahoo_answer(topic, place, status, answer).await;
        }
    }

    /// The series of results that need no token: what was published only.
    pub async fn yahoo_series(&self, symbol: &str, topic: &str) -> Result<String, Denied> {
        let now = chrono::Utc::now().timestamp();
        let symbol_in_url = urlencoding::encode(symbol);
        let url = format!(
            "{SERIES}/{symbol_in_url}?symbol={symbol_in_url}&type={SERIES_TYPES}&period1={}&period2={now}",
            now - SERIES_YEARS * 366 * DAY
        );
        let (status, body) = self.yahoo_call(topic, &url).await?;
        self.yahoo_answer(topic, symbol, status, body).await
    }

    async fn yahoo_slice(
        &self,
        symbol: &str,
        interval: Interval,
        from: i64,
        to: i64,
        more: &str,
    ) -> Result<History, Failure> {
        self.yahoo_pace().await;
        let url = format!(
            "{BASE}/{}?period1={from}&period2={to}&interval={}{more}",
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
    use crate::db::{repo, Db};
    use crate::error::ErrorLog;

    #[test]
    fn the_closes_before_a_split_are_given_back_as_they_were_quoted() {
        let body = r#"{"chart":{"result":[{"meta":{"currency":"USD","regularMarketPrice":13.0,
            "regularMarketTime":3500},"timestamp":[1000,2000,3000],
            "events":{"splits":{"2000":{"date":2000,"numerator":10.0,"denominator":1.0}}},
            "indicators":{"quote":[{"close":[11.0,12.0,null]}]}}],"error":null}}"#;
        let history = parse(body).unwrap();
        // The day without a close takes the last price.
        assert_eq!(
            history.as_quoted(),
            [(1000, 110.0), (2000, 12.0), (3500, 13.0)]
        );
    }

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

    #[tokio::test]
    async fn records_no_error_for_a_symbol_yahoo_has_nothing_about() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let market = Market::new(db.clone(), ErrorLog::new(db.clone(), || {})).unwrap();
        let recorded = || async {
            db.call(|conn| repo::app_errors_recent(conn, 10))
                .await
                .unwrap()
                .len()
        };

        let nothing = market.yahoo_answer("fund", "ABC", 404, "{}".into()).await;
        assert_eq!(nothing, Err(Denied::Symbol));
        assert_eq!(recorded().await, 0);

        let refused = market.yahoo_answer("fund", "ABC", 429, String::new()).await;
        assert_eq!(refused, Err(Denied::Unavailable));
        assert_eq!(recorded().await, 1);
    }

    #[test]
    fn takes_only_plain_text_for_a_token() {
        assert!(is_token("aB3/x.Zk9q"));
        assert!(!is_token(""));
        assert!(!is_token("Too Many Requests"));
        assert!(!is_token("<html></html>"));
        assert!(!is_token(r#"{"finance":null}"#));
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
