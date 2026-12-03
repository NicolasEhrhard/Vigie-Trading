//! The paths listed in `docs/tr-correspondances.md`. Unknown fields are ignored.

use std::collections::HashMap;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::error::AppError;

/// Reads an answer. The caller records the failure under the name of its request.
pub fn read<T: DeserializeOwned>(value: Value) -> Result<T, AppError> {
    serde_json::from_value(value)
        .map_err(|error| AppError::Invalid(format!("Réponse inattendue : {error}")))
}

#[derive(Debug, Deserialize)]
pub struct AccountPairs {
    pub accounts: Vec<AccountPair>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPair {
    pub securities_account_number: String,
    pub product_type: String,
}

#[derive(Debug, Deserialize)]
pub struct CompactPortfolio {
    pub categories: Vec<PortfolioCategory>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioCategory {
    pub category_type: String,
    pub positions: Vec<Position>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub isin: String,
    #[serde(deserialize_with = "number")]
    pub net_size: f64,
    #[serde(deserialize_with = "number")]
    pub average_buy_in: f64,
    pub name: String,
    pub instrument_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instrument {
    pub isin: String,
    pub short_name: String,
    pub type_id: String,
    #[serde(default)]
    pub exchange_ids: Vec<String>,
    #[serde(default)]
    pub home_symbol: Option<String>,
    #[serde(default)]
    pub product_eligibilities: HashMap<String, Eligibility>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default, deserialize_with = "lenient")]
    pub company: Option<InstrumentCompany>,
    #[serde(default, deserialize_with = "lenient")]
    pub market_cap: Option<MarketCap>,
    #[serde(default, deserialize_with = "lenient")]
    pub fund_info: Option<FundInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentCompany {
    /// Unix milliseconds.
    #[serde(default, deserialize_with = "optional_number")]
    pub ipo_date: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketCap {
    #[serde(default, deserialize_with = "optional_number")]
    pub value: Option<f64>,
    #[serde(default)]
    pub currency_id: Option<String>,
}

/// What the sheet of a fund says about it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundInfo {
    /// Yearly costs, in percent.
    #[serde(default, deserialize_with = "optional_number")]
    pub ter: Option<f64>,
    /// `physical` or `synthetic`.
    #[serde(default)]
    pub method: Option<String>,
    /// `accumulating` or `distributing`.
    #[serde(default)]
    pub use_of_profits: Option<String>,
    #[serde(default)]
    pub use_of_profits_display_name: Option<String>,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    pub launch_date: Option<String>,
    /// Currency the fund is quoted in by its issuer.
    #[serde(default)]
    pub currency: Option<String>,
}

/// A classification of the instrument: `sector`, `country`, `index`...
#[derive(Debug, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Deserialize)]
pub struct Eligibility {
    pub status: String,
}

impl Instrument {
    /// `None` when Trade Republic says nothing about the PEA.
    pub fn pea_eligible(&self) -> Option<bool> {
        match self
            .product_eligibilities
            .get("TAX_WRAPPER_FR")?
            .status
            .as_str()
        {
            "ELIGIBLE" => Some(true),
            "NOT_ELIGIBLE" => Some(false),
            _ => None,
        }
    }
}

/// Value of the `instruments.kind` column.
pub fn instrument_kind(type_id: &str) -> &'static str {
    match type_id {
        "stock" => "STOCK",
        "fund" => "ETF",
        "crypto" => "CRYPTO",
        _ => "OTHER",
    }
}

#[derive(Debug, Deserialize)]
pub struct Ticker {
    pub last: Quote,
    /// Close of the previous day.
    pub pre: Quote,
    /// The price to sell at.
    #[serde(default)]
    pub bid: Option<Quote>,
    /// The price to buy at.
    #[serde(default)]
    pub ask: Option<Quote>,
}

impl Ticker {
    /// The price a position is worth. For a share or a fund, Trade Republic counts it
    /// halfway between selling and buying; `last` is the selling side. A crypto keeps
    /// `last`.
    pub fn value_price(&self, isin: &str) -> f64 {
        match (&self.bid, &self.ask) {
            (Some(bid), Some(ask))
                if !isin.starts_with("XF") && bid.price > 0.0 && ask.price >= bid.price =>
            {
                (bid.price + ask.price) / 2.0
            }
            _ => self.last.price,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Quote {
    #[serde(deserialize_with = "number")]
    pub price: f64,
    /// Unix milliseconds.
    #[serde(default)]
    pub time: i64,
}

#[derive(Debug, Deserialize)]
pub struct SearchAnswer {
    pub results: Vec<SearchResult>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub isin: String,
    pub name: String,
    pub instrument_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEntry {
    pub instrument_id: String,
}

#[derive(Debug, Deserialize)]
pub struct PriceHistory {
    pub aggregates: Vec<Aggregate>,
    /// Length of one aggregate, in milliseconds.
    #[serde(default)]
    pub resolution: i64,
}

#[derive(Debug, Deserialize)]
pub struct Aggregate {
    /// Unix milliseconds.
    pub time: i64,
    #[serde(deserialize_with = "number")]
    pub close: f64,
}

/// The detailed sheet of a company. Everything is optional: an ETF or a crypto-currency
/// gets the same shape, empty.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StockDetails {
    #[serde(deserialize_with = "lenient_default")]
    pub company: Company,
    #[serde(deserialize_with = "lenient_default")]
    pub analyst_rating: AnalystRating,
    #[serde(deserialize_with = "lenient_default")]
    pub aggregated_dividends: Vec<AggregatedDividend>,
    #[serde(deserialize_with = "lenient_default")]
    pub events: Vec<StockEvent>,
    #[serde(deserialize_with = "lenient_default")]
    pub past_events: Vec<StockEvent>,
    /// The dividends paid or announced, and the next one expected.
    #[serde(deserialize_with = "lenient_default")]
    pub dividends: Vec<EventDividend>,
    #[serde(deserialize_with = "lenient_default")]
    pub expected_dividend: Option<EventDividend>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Company {
    pub description: Option<String>,
    #[serde(deserialize_with = "optional_number")]
    pub market_cap_snapshot: Option<f64>,
    pub market_cap_currency: Option<String>,
    #[serde(deserialize_with = "optional_number")]
    pub pe_ratio_snapshot: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub eps: Option<f64>,
    pub eps_currency: Option<String>,
    #[serde(deserialize_with = "optional_number")]
    pub beta: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub employee_count: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AnalystRating {
    pub recommendations: Option<Recommendations>,
    pub target_price: Option<TargetPrice>,
}

/// Number of opinions in each of the five categories.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Recommendations {
    #[serde(deserialize_with = "optional_number")]
    pub buy: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub hold: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub outperform: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub sell: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub underperform: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TargetPrice {
    #[serde(deserialize_with = "optional_number")]
    pub average: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub high: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub low: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AggregatedDividend {
    /// `YYYY-MM-DD`, the first day of the year.
    pub period_start_date: String,
    pub projected: Option<bool>,
    /// A fraction: `0.05826` is 5.826 %.
    #[serde(deserialize_with = "optional_number")]
    pub yield_value: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct StockEvent {
    /// Unix milliseconds.
    #[serde(deserialize_with = "optional_number")]
    pub timestamp: Option<f64>,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub dividend: Option<EventDividend>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventDividend {
    #[serde(deserialize_with = "optional_number")]
    pub amount: Option<f64>,
    pub amount_currency: Option<String>,
    /// `YYYY-MM-DD`.
    pub ex_date: Option<String>,
    pub payment_date: Option<String>,
}

/// One news item. Only `createdAt` and `headline` are known from `ref/pytr`; the other
/// two names are guesses, because the answers recorded so far were empty.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    /// Unix milliseconds.
    #[serde(deserialize_with = "number")]
    pub created_at: f64,
    pub headline: String,
    #[serde(default, alias = "provider")]
    pub source: Option<String>,
    #[serde(default, alias = "link")]
    pub url: Option<String>,
}

/// The answer to `neonNews`: a list. An item that cannot be read is left out.
pub fn read_news(value: Value) -> Result<Vec<NewsItem>, AppError> {
    let Value::Array(items) = value else {
        return Err(AppError::Invalid(
            "Réponse inattendue : la liste des actualités est attendue".into(),
        ));
    };
    Ok(items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportJob {
    pub job_id: String,
    pub status: String,
}

/// Trade Republic writes most figures as texts.
fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let parsed = match &value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    parsed
        .filter(|number: &f64| number.is_finite())
        .ok_or_else(|| D::Error::custom(format!("not a number: {value}")))
}

/// A number written as a text or as a number; `null` and absent give `None`.
fn optional_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match &value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|number: &f64| number.is_finite()))
}

/// Reads a part of an answer that is only shown: a shape that does not fit gives `None`.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

fn lenient_default<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    Ok(lenient(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn check<T: DeserializeOwned>(name: &str, value: Value) -> T {
        read(value).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    #[test]
    fn reads_news_and_leaves_out_what_cannot_be_read() {
        let items = read_news(serde_json::json!([
            { "createdAt": 1_796_000_000_000_i64, "headline": "Titre", "source": "Agence",
              "url": "https://example.com/a" },
            { "createdAt": "1796000100000", "headline": "Autre", "provider": "Source 2",
              "link": "https://example.com/b" },
            { "headline": "Sans date" }
        ]))
        .unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].created_at, 1_796_000_000_000.0);
        assert_eq!(items[1].source.as_deref(), Some("Source 2"));
        assert_eq!(items[1].url.as_deref(), Some("https://example.com/b"));
        assert!(read_news(serde_json::json!({ "error": "x" })).is_err());
    }

    #[test]
    fn reads_every_sample_file() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-samples");
        let mut read_files = 0;
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let value: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let topic = name.split('-').next().unwrap();
            match topic {
                "accountPairs" => {
                    let pairs: AccountPairs = check(&name, value);
                    let kinds: Vec<&str> = pairs
                        .accounts
                        .iter()
                        .map(|a| a.product_type.as_str())
                        .collect();
                    assert_eq!(kinds, ["DEFAULT", "TAX_WRAPPER"]);
                }
                "compactPortfolioByType" => {
                    let portfolio: CompactPortfolio = check(&name, value);
                    assert!(portfolio.categories.iter().all(|c| !c.positions.is_empty()));
                }
                "instrument" => {
                    let instrument: Instrument = check(&name, value);
                    assert!(!instrument.exchange_ids.is_empty());
                    let expected = match name.as_str() {
                        "instrument-fr" => Some(true),
                        "instrument-us" | "instrument-etf" => Some(false),
                        _ => None,
                    };
                    assert_eq!(instrument.pea_eligible(), expected, "{name}");
                    if name == "instrument-fr" {
                        let sector = instrument.tags.iter().find(|tag| tag.kind == "sector");
                        assert_eq!(sector.map(|tag| tag.name.as_str()), Some("Pétrole & Gaz"));
                        assert!(instrument.tags.iter().any(|tag| tag.kind == "country"));
                        let ipo = instrument
                            .company
                            .as_ref()
                            .and_then(|company| company.ipo_date);
                        assert_eq!(ipo, Some(117_849_600_000.0));
                        let cap = instrument.market_cap.as_ref().and_then(|cap| cap.value);
                        assert_eq!(cap, Some(179_396_700_000.0));
                    }
                    if name == "instrument-etf" {
                        let fund = instrument.fund_info.expect("fund info");
                        assert_eq!(fund.ter, Some(0.19));
                        assert_eq!(fund.method.as_deref(), Some("physical"));
                        assert_eq!(fund.use_of_profits.as_deref(), Some("accumulating"));
                        assert_eq!(fund.launch_date.as_deref(), Some("2011-04-13"));
                        let cap = instrument.market_cap.as_ref().and_then(|cap| cap.value);
                        assert_eq!(cap, Some(808_928_966.87));
                    }
                }
                "stockDetails" => {
                    let details: StockDetails = check(&name, value);
                    match name.as_str() {
                        "stockDetails-fr" => {
                            let company = &details.company;
                            assert_eq!(company.market_cap_snapshot, Some(179_396_700_000.0));
                            assert_eq!(company.pe_ratio_snapshot, Some(8.6));
                            assert_eq!(company.employee_count, Some(102_887.0));
                            assert!(company.description.is_some());
                            let opinions = details.analyst_rating.recommendations.unwrap();
                            assert_eq!(opinions.buy, Some(9.0));
                            assert_eq!(opinions.outperform, Some(8.0));
                            assert_eq!(opinions.hold, Some(6.0));
                            let target = details.analyst_rating.target_price.unwrap();
                            assert!((target.average.unwrap() - 88.786_5).abs() < 1e-3);
                            assert_eq!(details.events.len(), 9);
                            let first = &details.events[0];
                            assert_eq!(first.kind.as_deref(), Some("DIVIDEND"));
                            assert_eq!(first.title, "Dividendes");
                            assert_eq!(first.dividend.as_ref().unwrap().amount, Some(0.9));
                            let last_year = &details.aggregated_dividends[1];
                            assert_eq!(last_year.projected, Some(false));
                            assert_eq!(last_year.yield_value, Some(0.05826));
                        }
                        "stockDetails-us" => {
                            assert!(details.company.description.is_none());
                            assert_eq!(details.company.beta, Some(1.71738));
                            assert_eq!(details.events.len(), 5);
                            assert!(details.aggregated_dividends[0].yield_value.is_none());
                        }
                        _ => {
                            // An ETF and a crypto-currency get an empty sheet.
                            assert!(details.company.market_cap_snapshot.is_none());
                            assert!(details.analyst_rating.recommendations.is_none());
                            assert!(details.events.is_empty());
                        }
                    }
                }
                "neonNews" => {
                    // The recorded answers were empty lists.
                    assert!(read_news(value).unwrap().is_empty());
                }
                "ticker" => {
                    let ticker: Ticker = check(&name, value);
                    assert!(ticker.last.price > 0.0 && ticker.pre.price > 0.0);
                    // The samples are shares: halfway between the two sides, when both.
                    let (bid, ask) = (ticker.bid.as_ref(), ticker.ask.as_ref());
                    let (bid, ask) = (bid.unwrap().price, ask.unwrap().price);
                    let share = ticker.value_price("FR0000120271");
                    assert!((share - (bid + ask) / 2.0).abs() < 1e-9);
                    assert_eq!(ticker.value_price("XF000BTC0017"), ticker.last.price);
                }
                "neonSearch" => {
                    let answer: SearchAnswer = check(&name, value);
                    assert!(!answer.results.is_empty());
                }
                "watchlist" => {
                    let entries: Vec<WatchEntry> = check(&name, value);
                    assert!(!entries.is_empty());
                }
                "aggregateHistoryLight" => {
                    let history: PriceHistory = check(&name, value);
                    assert_eq!(history.aggregates.len(), 253);
                }
                "export" => {
                    let job: ExportJob = check(&name, value["status"].clone());
                    assert_eq!(job.status, "COMPLETED");
                }
                // Recorded for reference: the application does not read them.
                "account"
                | "relationships"
                | "neonSearchTags"
                | "timelineTransactions"
                | "timelineDetailV2"
                | "instrumentSuitability" => {}
                _ => panic!("sample without a model: {name}"),
            }
            read_files += 1;
        }
        assert_eq!(read_files, 29);
    }
}
