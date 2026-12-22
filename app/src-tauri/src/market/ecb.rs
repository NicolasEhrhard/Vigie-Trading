//! The reference rates of the European Central Bank, for the closes that are not in euros
//! (PLAN-11 D6). Kept with the candles, under the source `ECB` and the code of the currency.

use std::collections::BTreeMap;

use chrono::{NaiveDate, NaiveTime, Utc};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader;

use crate::db::repo;
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::Market;

pub const ECB: &str = "ECB";
/// Every day since 1999, and the last ninety days. The other service of the bank, by currency and
/// period, takes half a minute to answer.
const HISTORY: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.xml";
const RECENT: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml";
/// The recent file is enough while the rates kept are not older.
const RECENT_DAYS: i64 = 80;
const TOPIC: &str = "rates";
const DAY: i64 = 86_400;
/// The rates change once a day, in the afternoon.
const FRESH_SECS: i64 = 3 * 3600;
/// Asked again: a rate may be published late.
const OVERLAP_DAYS: i64 = 7;

/// Units of a currency for one euro, by day.
pub type Rates = BTreeMap<NaiveDate, f64>;

/// The days and the rates of one currency in a file of the bank; `None` when it is not one.
fn parse(body: &str, currency: &str) -> Option<Vec<(NaiveDate, f64)>> {
    let mut reader = Reader::from_str(body);
    let mut day: Option<NaiveDate> = None;
    let mut days = 0;
    let mut rates = Vec::new();
    loop {
        let element = match reader.read_event().ok()? {
            XmlEvent::Eof => break,
            XmlEvent::Start(element) | XmlEvent::Empty(element) => element,
            _ => continue,
        };
        if element.local_name().as_ref() != "Cube" {
            continue;
        }
        let attribute = |name: &str| {
            let found = element.try_get_attribute(name).ok()??;
            Some(found.value.into_owned())
        };
        if let Some(time) = attribute("time") {
            day = time.parse().ok();
            days += 1;
        }
        if attribute("currency").as_deref() != Some(currency) {
            continue;
        }
        let rate: Option<f64> = attribute("rate").and_then(|rate| rate.parse().ok());
        if let (Some(day), Some(rate)) = (day, rate.filter(|rate| *rate > 0.0)) {
            rates.push((day, rate));
        }
    }
    rates.sort_by_key(|(day, _)| *day);
    (days > 0).then_some(rates)
}

fn noon(day: NaiveDate) -> i64 {
    day.and_time(NaiveTime::MIN).and_utc().timestamp() + DAY / 2
}

fn by_day(candles: &[Candle]) -> Rates {
    candles
        .iter()
        .filter_map(|candle| {
            let day = chrono::DateTime::from_timestamp(candle.t, 0)?.date_naive();
            Some((day, candle.c))
        })
        .collect()
}

impl Market {
    /// The rates of `currency` since `from`, completed when they are old. Those already kept
    /// serve when the bank does not answer.
    pub async fn ecb_rates(&self, currency: &str, from: NaiveDate) -> Result<Rates, AppError> {
        let kept = by_day(&self.cached(ECB, currency, Interval::D1).await?);
        let key = currency.to_owned();
        let fetched = self
            .db
            .call(move |conn| repo::candle_fetched_at(conn, ECB, &key, Interval::D1.as_str()))
            .await?;
        let now = Utc::now().timestamp();
        // A week before the day asked for: the bank does not publish every day.
        let start = from - chrono::Duration::days(OVERLAP_DAYS);
        let covered = kept.keys().next().is_some_and(|first| *first <= from);
        if covered && fetched.is_some_and(|at| now - at < FRESH_SECS) {
            return Ok(kept);
        }
        let since = match kept.keys().next_back() {
            Some(last) if covered => *last - chrono::Duration::days(OVERLAP_DAYS),
            _ => start,
        };
        match self.ecb_fetch(currency, since).await {
            Ok(rates) if !rates.is_empty() => {
                let candles: Vec<Candle> = rates
                    .iter()
                    .map(|(day, rate)| Candle {
                        t: noon(*day),
                        o: *rate,
                        h: *rate,
                        l: *rate,
                        c: *rate,
                        v: 0.0,
                    })
                    .collect();
                let key = currency.to_owned();
                self.db
                    .call(move |conn| {
                        let first = candles.first().map(|candle| candle.t);
                        let unit = Interval::D1.as_str();
                        repo::candles_store(conn, ECB, &key, unit, first, &candles, None, now)
                    })
                    .await?;
                Ok(by_day(&self.cached(ECB, currency, Interval::D1).await?))
            }
            Ok(_) => Ok(kept),
            Err(error) if kept.is_empty() => Err(error),
            Err(_) => Ok(kept),
        }
    }

    async fn ecb_fetch(
        &self,
        currency: &str,
        since: NaiveDate,
    ) -> Result<Vec<(NaiveDate, f64)>, AppError> {
        let recent = (Utc::now().date_naive() - since).num_days() <= RECENT_DAYS;
        let url = if recent { RECENT } else { HISTORY };
        let response = self.send(ECB, TOPIC, self.http.get(url)).await?;
        if response.status >= 400 {
            return Err(AppError::Market {
                r#source: ECB.into(),
                message: format!("HTTP {}", response.status),
            });
        }
        match parse(&response.body, currency) {
            Some(mut rates) => {
                rates.retain(|(day, _)| *day >= since);
                Ok(rates)
            }
            None => Err(self
                .unusable(ECB, TOPIC, format!("{currency} : réponse inattendue"))
                .await),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_rates_of_one_currency() {
        let body = r#"<?xml version="1.0"?><gesmes:Envelope xmlns:gesmes="g" xmlns="e"><Cube>
            <Cube time="2026-12-21"><Cube currency="USD" rate="1.0707"/><Cube currency="GBP" rate="0.83"/></Cube>
            <Cube time="2026-12-18"><Cube currency="USD" rate="1.0704"/></Cube>
            <Cube time="2026-12-17"><Cube currency="USD" rate="N/A"/></Cube></Cube></gesmes:Envelope>"#;
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        assert_eq!(
            parse(body, "USD").unwrap(),
            [(day("2026-12-18"), 1.0704), (day("2026-12-21"), 1.0707)]
        );
        // A currency the bank does not follow has no rate; a page that is no file is an error.
        assert_eq!(parse(body, "XXX"), Some(Vec::new()));
        assert_eq!(parse("<html><p>no</p></html>", "USD"), None);
    }
}
