//! Results of companies and content of funds, kept in `market_documents` (PLAN-4 § 4.1).
//! The choice of the symbol is the one of `docs/yahoo-correspondances.md`.

use chrono::{Days, NaiveDate, Utc};
use serde_json::Value;

use crate::db::{expectations, repo};
use crate::domain::bilan::paris_day;
use crate::domain::earnings;
use crate::error::AppError;
use crate::market::yahoo::Denied;
use crate::market::{Market, YAHOO};
use crate::tr::models::StockDetails;

pub const EARNINGS: &str = "earnings";
pub const FUND: &str = "fund";
const EARNINGS_MODULES: &str = "earningsHistory,earnings,calendarEvents,assetProfile";
const FUND_MODULES: &str = "topHoldings,fundProfile";
const MAX_AGE: i64 = 24 * 3600;

/// What Yahoo is asked about an instrument of this kind; nothing for a crypto-currency.
pub fn topic_of(kind: &str) -> Option<&'static str> {
    match kind {
        "STOCK" => Some(EARNINGS),
        "ETF" => Some(FUND),
        _ => None,
    }
}

/// Kept when Yahoo has nothing for any symbol, so that they wait a day before the next try.
const NOTHING: &str = "{}";

/// The score of an answer that holds all that is hoped.
const COMPLETE: u8 = 2;

/// How much an answer holds: 0 for nothing of use.
fn score(topic: &str, json: &str) -> u8 {
    let Ok(answer) = serde_json::from_str::<Value>(json) else {
        return 0;
    };
    let filled = |value: Option<&Value>| {
        value
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    };
    let result = answer.pointer("/quoteSummary/result/0");
    if topic == FUND {
        let part = |name: &str| filled(result.and_then(|r| r.pointer(name)));
        return if part("/topHoldings/holdings") {
            COMPLETE
        } else {
            u8::from(part("/topHoldings/sectorWeightings"))
        };
    }
    // The series without a token only count when no summary can be had.
    let series = answer
        .pointer("/timeseries/result")
        .and_then(Value::as_array)
        .is_some_and(|list| {
            list.iter().any(|series| {
                filled(series.get("quarterlyDilutedEPS"))
                    || filled(series.get("quarterlyTotalRevenue"))
            })
        });
    if series {
        1
    } else if filled(result.and_then(|r| r.pointer("/earningsHistory/history"))) {
        COMPLETE
    } else {
        0
    }
}

/// An answer kept before the sector of the company was asked with it.
fn lacks_profile(topic: &str, json: &str) -> bool {
    topic == EARNINGS
        && serde_json::from_str::<Value>(json).is_ok_and(|answer| {
            answer
                .pointer("/quoteSummary/result/0")
                .is_some_and(|result| result.get("assetProfile").is_none())
        })
}

/// At most one call a day, and one more the day after results.
fn is_due(last: Option<i64>, releases: &[NaiveDate], now: i64) -> bool {
    let Some(last) = last else {
        return true;
    };
    if now - last >= MAX_AGE {
        return true;
    }
    let (Some(today), Some(asked)) = (paris_day(now), paris_day(last)) else {
        return false;
    };
    asked < today
        && today
            .checked_sub_days(Days::new(1))
            .is_some_and(|yesterday| releases.contains(&yesterday))
}

struct Known {
    /// Yahoo symbols, main exchange first.
    symbols: Vec<String>,
    /// `(symbol, json, fetched_at)`.
    cached: Option<(String, String, i64)>,
    releases: Vec<NaiveDate>,
}

impl Market {
    /// Asks Yahoo again about an instrument when it is time to.
    /// Returns whether what is kept changed.
    pub async fn update_fundamentals(&self, isin: &str) -> Result<bool, AppError> {
        // Held for one instrument at a time, so that it is not asked twice at once.
        let mut tried = self.fundamentals_tried.lock().await;
        let Some((topic, known)) = self.known(isin).await? else {
            return Ok(false);
        };
        let now = Utc::now().timestamp();
        let key = (isin.to_owned(), topic);
        // Also counts the calls that gave nothing to keep.
        let last = known
            .cached
            .as_ref()
            .filter(|(_, json, _)| !lacks_profile(topic, json))
            .map(|(_, _, at)| *at)
            .max(tried.get(&key).copied());
        if !is_due(last, &known.releases, now) {
            return Ok(false);
        }
        tried.insert(key, now);

        let kept_score = known
            .cached
            .as_ref()
            .map_or(0, |(_, json, _)| score(topic, json));
        // A symbol that answered is then the only one asked.
        let symbols = match &known.cached {
            Some((symbol, _, _)) if kept_score > 0 => vec![symbol.clone()],
            _ => known.symbols,
        };
        let Some((symbol, json, new_score)) = self.ask(topic, &symbols).await else {
            return Ok(false);
        };
        // What was kept is never replaced by less.
        let (symbol, json) = match known.cached.as_ref() {
            Some((symbol, kept, _)) if new_score < kept_score => (symbol.clone(), kept.clone()),
            _ => (symbol, json),
        };
        let changed = known
            .cached
            .as_ref()
            .is_none_or(|(_, kept, _)| *kept != json);
        // Only what has just been received is a new observation.
        let received = new_score >= kept_score;
        let (isin, previous) = (isin.to_owned(), known.cached);
        self.db
            .call(move |conn| {
                let tx = conn.transaction()?;
                if topic == EARNINGS {
                    if expectations::archive_enabled(&tx)? {
                        // What is about to be replaced is kept first.
                        if let Some((symbol, json, at)) = &previous {
                            expectations::archive_answer(&tx, &isin, symbol, json, *at)?;
                        }
                        if received {
                            expectations::archive_answer(&tx, &isin, &symbol, &json, now)?;
                        }
                    }
                    let code = if score(topic, &json) > 0 {
                        "OK"
                    } else {
                        "EMPTY"
                    };
                    let dataset = format!("{topic}:{symbol}");
                    expectations::source_status_set(&tx, YAHOO, &dataset, now, code)?;
                }
                repo::market_document_save(&tx, YAHOO, &symbol, topic, &json, now)?;
                tx.commit()?;
                Ok(())
            })
            .await?;
        Ok(changed)
    }

    async fn known(&self, isin: &str) -> Result<Option<(&'static str, Known)>, AppError> {
        let isin = isin.to_owned();
        self.db
            .call(move |conn| {
                let Some(instrument) = repo::instrument_get(conn, &isin)? else {
                    return Ok(None);
                };
                let Some(topic) = topic_of(&instrument.kind) else {
                    return Ok(None);
                };
                let symbols: Vec<String> = repo::sources(conn, &isin)?
                    .into_iter()
                    .filter(|source| source.source == YAHOO)
                    .map(|source| source.symbol)
                    .collect();
                if symbols.is_empty() {
                    return Ok(None);
                }
                let cached = repo::market_document(conn, &isin, YAHOO, topic)?;
                let mut releases = Vec::new();
                if topic == EARNINGS {
                    if let Some((json, _)) = repo::document_get(conn, &isin, "stockDetails")? {
                        let details: StockDetails = serde_json::from_str(&json).unwrap_or_default();
                        releases = earnings::release_days(&details);
                    }
                    if let Some((_, json, _)) = &cached {
                        releases.extend(earnings::figures(json).next.map(|next| next.day));
                    }
                }
                Ok(Some((
                    topic,
                    Known {
                        symbols,
                        cached,
                        releases,
                    },
                )))
            })
            .await
    }

    /// The best answer among `symbols`, asked in turn: `(symbol, json, score)`; an empty one
    /// when Yahoo has nothing for any of them. Failures are recorded by the calls.
    async fn ask(&self, topic: &'static str, symbols: &[String]) -> Option<(String, String, u8)> {
        let modules = if topic == EARNINGS {
            EARNINGS_MODULES
        } else {
            FUND_MODULES
        };
        let mut best: Option<(String, String, u8)> = None;
        let mut token_refused = false;
        for symbol in symbols {
            let mut answer = if token_refused {
                self.yahoo_series(symbol, topic).await
            } else {
                self.yahoo_summary(symbol, modules, topic).await
            };
            // Only results have a source that needs no token.
            if matches!(answer, Err(Denied::Access)) && topic == EARNINGS && !token_refused {
                token_refused = true;
                answer = self.yahoo_series(symbol, topic).await;
            }
            let json = match answer {
                Ok(json) => json,
                Err(Denied::Symbol) => continue,
                // Nothing can be concluded from the symbols already asked.
                Err(Denied::Access | Denied::Unavailable) => {
                    return best.filter(|(_, _, found)| *found > 0);
                }
            };
            let found = score(topic, &json);
            if best.as_ref().is_none_or(|(_, _, held)| found > *held) {
                best = Some((symbol.clone(), json, found));
            }
            // The series cannot do better than what one symbol gave.
            if found == COMPLETE || (token_refused && found > 0) {
                break;
            }
        }
        best.or_else(|| {
            symbols
                .first()
                .map(|symbol| (symbol.clone(), NOTHING.to_owned(), 0))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> &'static str {
        match name {
            "TSLA" => include_str!("../../../docs/yahoo-samples/quoteSummary-TSLA.json"),
            "TL0.DE" => include_str!("../../../docs/yahoo-samples/quoteSummary-TL0.DE.json"),
            "EUNL.DE" => include_str!("../../../docs/yahoo-samples/quoteSummary-EUNL.DE.json"),
            "CW8.PA" => include_str!("../../../docs/yahoo-samples/quoteSummary-CW8.PA.json"),
            "series" => include_str!("../../../docs/yahoo-samples/timeseries-TSLA.json"),
            _ => unreachable!(),
        }
    }

    #[test]
    fn tells_the_answers_worth_keeping_apart() {
        assert_eq!(score(EARNINGS, sample("TSLA")), 2);
        // Modules, but no result at all.
        assert_eq!(score(EARNINGS, sample("TL0.DE")), 0);
        assert_eq!(score(EARNINGS, sample("series")), 1);
        assert_eq!(score(FUND, sample("EUNL.DE")), 2);
        // Sectors without holdings.
        assert_eq!(score(FUND, sample("CW8.PA")), 1);
        assert_eq!(score(FUND, "<html>"), 0);
        assert_eq!(score(FUND, NOTHING), 0);
        assert_eq!(score(EARNINGS, NOTHING), 0);
        assert!(earnings::figures(NOTHING).quarters.is_empty());
    }

    #[test]
    fn asks_again_for_an_answer_without_the_sector() {
        assert!(lacks_profile(EARNINGS, sample("TSLA")));
        let with = r#"{"quoteSummary":{"result":[{"assetProfile":{}}]}}"#;
        assert!(!lacks_profile(EARNINGS, with));
        assert!(!lacks_profile(EARNINGS, NOTHING));
        assert!(!lacks_profile(FUND, sample("EUNL.DE")));
    }

    #[tokio::test]
    async fn a_new_answer_loses_the_revenue_that_was_expected() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let before = include_str!("../../../docs/exemples/attentes-reponse-1.json");
        let after = include_str!("../../../docs/exemples/attentes-reponse-2.json");
        let quarter: NaiveDate = "2026-09-30".parse().unwrap();
        let expected = earnings::figures(before).next.unwrap();
        assert_eq!(expected.period_end, Some(quarter));
        assert_eq!(expected.revenue_estimate, Some(1e9));

        let kept = db
            .call(move |conn| {
                repo::market_document_save(conn, YAHOO, "DEMO", EARNINGS, before, 1)?;
                repo::market_document_save(conn, YAHOO, "DEMO", EARNINGS, after, 2)?;
                Ok(
                    conn.query_row("SELECT json FROM market_documents", [], |row| {
                        row.get::<_, String>(0)
                    })?,
                )
            })
            .await
            .unwrap();
        // The cache holds one answer: the revenue expected of the quarter is gone, which is
        // why the observations are kept apart (PLAN-5 § 3.1).
        let now = earnings::figures(&kept);
        assert_eq!(now.quarters[0].period_end, quarter);
        assert_eq!(now.next.unwrap().revenue_estimate, Some(1.1e9));
    }

    #[test]
    fn asks_once_a_day_and_the_day_after_results() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let at = |text: &str| {
            chrono::DateTime::parse_from_rfc3339(text)
                .unwrap()
                .timestamp()
        };
        let evening = at("2026-10-21T20:00:00+02:00");
        let next_morning = at("2026-10-22T08:00:00+02:00");
        let releases = [day("2026-10-21")];
        assert!(is_due(None, &[], next_morning));
        assert!(!is_due(Some(evening), &[], next_morning));
        assert!(is_due(Some(evening), &releases, next_morning));
        // Once only that day.
        let later = at("2026-10-22T18:00:00+02:00");
        assert!(!is_due(Some(next_morning), &releases, later));
        assert!(is_due(Some(evening), &[], at("2026-10-22T20:00:00+02:00")));
    }

    #[tokio::test]
    #[ignore = "uses the network"]
    async fn asks_yahoo_about_a_company_and_a_fund() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = crate::db::Db::open_in_memory().unwrap();
        db.call(|conn| {
            for (isin, kind, symbols) in [
                ("US88160R1014", "STOCK", ["TL0.DE", "TSLA"]),
                ("IE00B4L5Y983", "ETF", ["EUNL.DE", "SXR8.DE"]),
            ] {
                repo::instrument_seed(conn, isin, isin, kind)?;
                let rows: Vec<repo::SourceRow> = (0..)
                    .zip(symbols)
                    .map(|(rank, symbol)| repo::SourceRow {
                        source: YAHOO.into(),
                        symbol: symbol.into(),
                        exch_code: None,
                        label: symbol.into(),
                        currency: None,
                        rank,
                    })
                    .collect();
                repo::sources_replace(conn, isin, &rows)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let errors = crate::error::ErrorLog::new(db.clone(), || {});
        let market = Market::new(db.clone(), errors).unwrap();
        for (isin, topic, symbol) in [
            ("US88160R1014", EARNINGS, "TSLA"),
            ("IE00B4L5Y983", FUND, "EUNL.DE"),
        ] {
            assert!(market.update_fundamentals(isin).await.unwrap(), "{isin}");
            let kept = db
                .call(move |conn| repo::market_document(conn, isin, YAHOO, topic))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(kept.0, symbol);
            assert_eq!(score(topic, &kept.1), COMPLETE);
            // Not asked a second time the same day.
            assert!(!market.update_fundamentals(isin).await.unwrap());
        }
    }
}
