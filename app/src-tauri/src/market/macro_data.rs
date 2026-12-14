//! The public feeds of the radar (PLAN-5 § 4.2), without key or cookie. A feed is read whole
//! or not at all.

use std::time::Duration;

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::domain::macro_data::{self, Observation, ECB, TREASURY};
use crate::market::Market;

const TIMEOUT: Duration = Duration::from_secs(15);
const TOPIC: &str = "macro";
const TREASURY_URL: &str = "https://home.treasury.gov/resource-center/data-chart-center/interest-rates/pages/xml?data=daily_treasury_yield_curve";
const ECB_URL: &str = "https://data-api.ecb.europa.eu/service/data";
const AGENT: &str = concat!("Vigie/", env!("CARGO_PKG_VERSION"), " (desktop app)");

/// One group of series fetched together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feed {
    pub source: &'static str,
    pub dataset: &'static str,
    /// The setting that turns it on.
    pub setting: &'static str,
    pub label: &'static str,
}

pub const FEEDS: [Feed; 3] = [
    Feed {
        source: TREASURY,
        dataset: "yield_curve",
        setting: "macro.treasury",
        label: "Trésor américain · courbe des taux",
    },
    Feed {
        source: ECB,
        dataset: "eurusd",
        setting: "macro.ecb",
        label: "BCE · EUR/USD",
    },
    Feed {
        source: ECB,
        dataset: "long_rates",
        setting: "macro.ecb",
        label: "BCE · taux longs France et Allemagne",
    },
];

/// What to ask: thirteen months of daily figures and thirty six of monthly ones the first
/// time, then the recent periods, the one before included for corrections.
pub fn requests(feed: Feed, first: bool, today: NaiveDate) -> Vec<String> {
    let since = |months: u32| {
        today
            .checked_sub_months(Months::new(months))
            .unwrap_or(today)
    };
    match feed.dataset {
        "yield_curve" if first => [since(13).year(), today.year() - 1, today.year()]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|year| format!("{TREASURY_URL}&field_tdr_date_value={year}"))
            .collect(),
        "yield_curve" => [since(1), today]
            .iter()
            .map(|day| {
                format!(
                    "{TREASURY_URL}&field_tdr_date_value_month={}",
                    day.format("%Y%m")
                )
            })
            .collect(),
        "eurusd" => {
            let from = if first {
                since(13)
            } else {
                today.checked_sub_days(Days::new(45)).unwrap_or(today)
            };
            vec![format!(
                "{ECB_URL}/EXR/D.USD.EUR.SP00.A?startPeriod={from}&format=csvdata"
            )]
        }
        _ => vec![format!(
            "{ECB_URL}/IRS/M.FR+DE.L.L40.CI.0000.EUR.N.Z?startPeriod={}&format=csvdata",
            since(if first { 36 } else { 4 }).format("%Y-%m")
        )],
    }
}

/// Why a feed could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// `NETWORK`, `INVALID` or `HTTP_<status>`.
    pub code: String,
    /// Seconds the source asked to wait.
    pub retry_after: Option<u64>,
}

pub fn parse(feed: Feed, body: &str) -> Result<Vec<Observation>, String> {
    if feed.source == TREASURY {
        macro_data::parse_treasury(body)
    } else {
        macro_data::parse_ecb(body)
    }
}

impl Market {
    /// Every figure of the requests, or nothing: one failure loses the whole feed.
    pub async fn macro_feed(
        &self,
        feed: Feed,
        urls: &[String],
    ) -> Result<Vec<Observation>, Failure> {
        let failure = |code: String, retry_after| Failure { code, retry_after };
        let mut found = Vec::new();
        for url in urls {
            let request = self
                .http
                .get(url)
                .header("user-agent", AGENT)
                .timeout(TIMEOUT);
            let response = self
                .fetch(feed.source, TOPIC, request)
                .await
                .map_err(|_| failure("NETWORK".into(), None))?;
            if response.status != 200 {
                self.errors
                    .record_error(feed.source, TOPIC, &format!("HTTP {}", response.status))
                    .await;
                return Err(failure(
                    format!("HTTP_{}", response.status),
                    response.retry_after,
                ));
            }
            match parse(feed, &response.body) {
                Ok(observations) => found.extend(observations),
                Err(why) => {
                    self.errors.record_error(feed.source, TOPIC, &why).await;
                    return Err(failure("INVALID".into(), None));
                }
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_a_history_once_then_for_the_recent_periods() {
        let today: NaiveDate = "2027-01-03".parse().unwrap();
        let first = requests(FEEDS[0], true, today);
        assert_eq!(first.len(), 3);
        assert!(first[0].ends_with("field_tdr_date_value=2025"));
        let later = requests(FEEDS[0], false, today);
        assert!(later[0].ends_with("field_tdr_date_value_month=202612"));
        assert!(later[1].ends_with("field_tdr_date_value_month=202701"));
        assert!(requests(FEEDS[1], true, today)[0].contains("startPeriod=2025-12-03"));
        assert!(requests(FEEDS[2], true, today)[0].contains("startPeriod=2024-01&"));
        assert!(requests(FEEDS[2], false, today)[0].contains("startPeriod=2026-09&"));
    }
}
