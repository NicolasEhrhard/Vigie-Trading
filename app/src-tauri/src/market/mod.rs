//! Public services: chart prices (OpenFIGI, Yahoo Finance, Binance), the symbol search of
//! TradingView and press headlines.

pub mod binance;
pub mod candles;
pub mod ecb;
pub mod fundamentals;
pub mod google_news;
pub mod openfigi;
pub mod resolver;
pub mod screener;
pub mod tradingview;
pub mod yahoo;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use reqwest::RequestBuilder;
use tokio::sync::broadcast;
use tokio::time::Instant;

use crate::db::Db;
use crate::error::{AppError, ErrorLog};

const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

pub const YAHOO: &str = "YAHOO";
pub const BINANCE: &str = "BINANCE";
pub const OPENFIGI: &str = "OPENFIGI";
pub const GOOGLE_NEWS: &str = "GOOGLE_NEWS";
pub const TRADINGVIEW: &str = "TRADINGVIEW";

pub struct Market {
    /// Has no cookie store: nothing of the Trade Republic session can leak here.
    http: reqwest::Client,
    db: Db,
    errors: ErrorLog,
    /// For the results and funds of Yahoo, which need its cookies; apart from every
    /// other client.
    yahoo_http: reqwest::Client,
    /// The token of Yahoo that goes with those cookies.
    yahoo_crumb: tokio::sync::Mutex<Option<String>>,
    /// When each instrument was last asked about, by topic.
    fundamentals_tried: tokio::sync::Mutex<HashMap<(String, &'static str), i64>>,
    /// Time of the last Yahoo call, to pace them.
    yahoo_last: tokio::sync::Mutex<Option<Instant>>,
    /// Times of the recent OpenFIGI calls, to respect its limit.
    openfigi_calls: tokio::sync::Mutex<Vec<Instant>>,
    /// Instruments searched in vain since the application started.
    unresolved: tokio::sync::Mutex<HashSet<String>>,
    /// Tells which series of daily candles has just been completed, as `(source, symbol)`.
    daily: broadcast::Sender<(String, String)>,
}

impl Market {
    pub fn new(db: Db, errors: ErrorLog) -> Result<Self, AppError> {
        Ok(Self {
            http: reqwest::Client::builder().timeout(HTTP_TIMEOUT).build()?,
            yahoo_http: reqwest::Client::builder()
                .cookie_store(true)
                .timeout(HTTP_TIMEOUT)
                .build()?,
            yahoo_crumb: Default::default(),
            fundamentals_tried: Default::default(),
            db,
            errors,
            yahoo_last: Default::default(),
            openfigi_calls: Default::default(),
            unresolved: Default::default(),
            daily: broadcast::channel(64).0,
        })
    }

    /// A market no service of which answers.
    #[cfg(test)]
    pub fn unreachable(db: Db, errors: ErrorLog) -> Self {
        let nowhere = || {
            reqwest::Client::builder()
                .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
                .build()
                .unwrap()
        };
        Self {
            http: nowhere(),
            yahoo_http: nowhere(),
            ..Self::new(db, errors).unwrap()
        }
    }

    /// The series of daily candles completed from now on.
    pub fn daily_updates(&self) -> broadcast::Receiver<(String, String)> {
        self.daily.subscribe()
    }

    fn daily_updated(&self, source: &str, symbol: &str) {
        // Nobody listens in the tests.
        let _ = self.daily.send((source.to_owned(), symbol.to_owned()));
    }

    /// Sends a request; any failure is recorded under `source` and `topic`.
    async fn send(
        &self,
        source: &str,
        topic: &str,
        request: RequestBuilder,
    ) -> Result<Response, AppError> {
        let response = self.fetch(source, topic, request).await?;
        if response.status >= 400 {
            let message = format!("HTTP {}: {}", response.status, response.body);
            self.errors.record_error(source, topic, &message).await;
        }
        Ok(response)
    }

    /// Sends a request; only a call without answer is recorded. The caller judges the status.
    async fn fetch(
        &self,
        source: &str,
        topic: &str,
        request: RequestBuilder,
    ) -> Result<Response, AppError> {
        let failed = |message: String| AppError::Market {
            r#source: source.to_owned(),
            message,
        };
        let result = async {
            let response = request.send().await.map_err(reqwest::Error::without_url)?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok());
            let body = response.text().await.map_err(reqwest::Error::without_url)?;
            Ok::<_, reqwest::Error>(Response {
                status,
                retry_after,
                body,
            })
        }
        .await;
        match result {
            Ok(response) => Ok(response),
            Err(error) => {
                let message = error.to_string();
                self.errors.record_error(source, topic, &message).await;
                Err(failed(message))
            }
        }
    }

    /// Records an unusable answer and returns it as an error.
    async fn unusable(&self, source: &str, topic: &str, message: String) -> AppError {
        self.errors.record_error(source, topic, &message).await;
        AppError::Market {
            r#source: source.to_owned(),
            message,
        }
    }
}

struct Response {
    status: u16,
    /// Seconds to wait, given with a "too many requests" answer.
    retry_after: Option<u64>,
    body: String,
}
