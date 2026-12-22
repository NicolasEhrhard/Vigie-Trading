//! The symbol search of TradingView: from a symbol or a name to an ISIN. It is the one its own
//! site calls, not a published API: an answer that changes is an error like any other, and what it
//! finds is only a suggestion until OpenFIGI agrees.

use std::collections::HashSet;

use serde::Deserialize;

use crate::error::AppError;
use crate::market::{Market, TRADINGVIEW};
use crate::xtb::matching::is_isin;

const URL: &str = "https://symbol-search.tradingview.com/symbol_search/v3/";
/// Without it the service answers 403.
const ORIGIN: &str = "https://www.tradingview.com";
const TOPIC: &str = "search";

/// One listing found.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Hit {
    pub symbol: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    /// `NASDAQ`, `XETR`, `EURONEXT`, `LSE`…
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub isin: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Answer {
    symbols: Vec<Hit>,
}

pub fn parse(body: &str) -> Result<Vec<Hit>, serde_json::Error> {
    serde_json::from_str::<Answer>(body).map(|answer| answer.symbols)
}

/// The shares and funds among the listings found, each title once, by its first listing:
/// neither a bond, a future nor a pair of currencies.
pub fn titles(hits: Vec<Hit>) -> Vec<Hit> {
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|hit| matches!(hit.kind.as_str(), "stock" | "dr" | "fund"))
        .filter(|hit| {
            let isin = hit.isin.as_deref().filter(|isin| is_isin(isin));
            isin.is_some_and(|isin| seen.insert(isin.to_owned()))
        })
        .collect()
}

impl Market {
    /// The listings a symbol or a name finds, best first.
    pub async fn search_symbols(&self, text: &str) -> Result<Vec<Hit>, AppError> {
        let params = [
            ("text", text),
            ("hl", "0"),
            ("lang", "en"),
            ("domain", "production"),
        ];
        let url = reqwest::Url::parse_with_params(URL, params).expect("a constant address");
        let request = self
            .http
            .get(url)
            .header("Origin", ORIGIN)
            .header("Referer", format!("{ORIGIN}/"));
        let response = self.send(TRADINGVIEW, TOPIC, request).await?;
        if response.status >= 400 {
            return Err(AppError::Market {
                r#source: TRADINGVIEW.into(),
                message: format!("HTTP {}", response.status),
            });
        }
        match parse(&response.body) {
            Ok(hits) => Ok(hits),
            Err(error) => {
                let message = format!("Réponse inattendue : {error}");
                Err(self.unusable(TRADINGVIEW, TOPIC, message).await)
            }
        }
    }
}
