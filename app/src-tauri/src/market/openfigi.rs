//! Finds the exchanges where an instrument is listed (§ 4.2).

use std::time::Duration;

use serde::Deserialize;
use serde_json::json;
use tokio::time::{sleep, Instant};

use crate::error::AppError;
use crate::market::{Market, OPENFIGI};

const URL: &str = "https://api.openfigi.com/v3/mapping";
const TOPIC: &str = "mapping";
pub const BATCH_SIZE: usize = 10;
const CALLS_PER_MINUTE: usize = 25;
const MINUTE: Duration = Duration::from_secs(60);
const DEFAULT_RETRY_SECS: u64 = 60;
const MAX_RETRIES: usize = 3;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    #[serde(default)]
    pub ticker: Option<String>,
    #[serde(default)]
    pub exch_code: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub security_type: Option<String>,
}

/// One element of the answer, in the order of the request.
#[derive(Debug, Deserialize)]
pub struct Mapping {
    #[serde(default)]
    pub data: Vec<Listing>,
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

pub fn parse(body: &str) -> Result<Vec<Mapping>, serde_json::Error> {
    serde_json::from_str(body)
}

impl Market {
    /// At most `BATCH_SIZE` instruments.
    pub async fn map_isins(&self, isins: &[String]) -> Result<Vec<Mapping>, AppError> {
        let body: Vec<_> = isins
            .iter()
            .map(|isin| json!({ "idType": "ID_ISIN", "idValue": isin }))
            .collect();
        for _ in 0..MAX_RETRIES {
            self.wait_for_openfigi().await;
            let request = self.http.post(URL).json(&body);
            let response = self.send(OPENFIGI, TOPIC, request).await?;
            if response.status == 429 {
                let seconds = response.retry_after.unwrap_or(DEFAULT_RETRY_SECS);
                sleep(Duration::from_secs(seconds)).await;
                continue;
            }
            if response.status >= 400 {
                return Err(AppError::Market {
                    r#source: OPENFIGI.into(),
                    message: format!("HTTP {}", response.status),
                });
            }
            let mappings = match parse(&response.body) {
                Ok(mappings) if mappings.len() == isins.len() => mappings,
                _ => {
                    let message = format!("Réponse inattendue : {}", response.body);
                    return Err(self.unusable(OPENFIGI, TOPIC, message).await);
                }
            };
            for (isin, mapping) in isins.iter().zip(&mappings) {
                if let Some(error) = &mapping.error {
                    let message = format!("{isin} : {error}");
                    self.errors.record_error(OPENFIGI, TOPIC, &message).await;
                }
            }
            return Ok(mappings);
        }
        Err(AppError::Market {
            r#source: OPENFIGI.into(),
            message: "too many requests".into(),
        })
    }

    async fn wait_for_openfigi(&self) {
        let mut calls = self.openfigi_calls.lock().await;
        calls.retain(|at| at.elapsed() < MINUTE);
        if calls.len() >= CALLS_PER_MINUTE {
            sleep(MINUTE.saturating_sub(calls[0].elapsed())).await;
            calls.remove(0);
        }
        calls.push(Instant::now());
    }
}
