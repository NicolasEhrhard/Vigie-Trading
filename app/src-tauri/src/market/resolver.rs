//! Chooses the exchanges of each instrument and the symbol to chart (§ 4.5).

use chrono::Utc;

use crate::db::repo::{self, SourceRow};
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::market::openfigi::{Listing, BATCH_SIZE};
use crate::market::yahoo::Failure;
use crate::market::{Market, BINANCE, YAHOO};

/// `(exchCode, label, Yahoo suffix)`, in order of preference.
const EXCHANGES: [(&str, &str, &str); 9] = [
    ("FP", "Euronext Paris", ".PA"),
    ("GY", "Xetra", ".DE"),
    ("NA", "Euronext Amsterdam", ".AS"),
    ("IM", "Borsa Italiana", ".MI"),
    ("LN", "Bourse de Londres", ".L"),
    ("US", "Bourses américaines", ""),
    ("BB", "Euronext Bruxelles", ".BR"),
    ("SM", "Bourse de Madrid", ".MC"),
    ("SW", "SIX Swiss Exchange", ".SW"),
];

/// Main exchange of the country given by the first two letters of the ISIN.
const HOME: [(&str, &str); 9] = [
    ("FR", "FP"),
    ("DE", "GY"),
    ("NL", "NA"),
    ("BE", "BB"),
    ("IT", "IM"),
    ("ES", "SM"),
    ("CH", "SW"),
    ("GB", "LN"),
    ("US", "US"),
];

const CHECK_DAYS: i64 = 5;
const CRYPTO_LABEL: &str = "Binance";
const CRYPTO_YAHOO_LABEL: &str = "Yahoo Finance";

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub exch_code: &'static str,
    pub label: &'static str,
    pub symbol: String,
}

/// The Yahoo symbols of the kept exchanges, main one first.
pub fn candidates(isin: &str, listings: &[Listing]) -> Vec<Candidate> {
    let home = HOME
        .iter()
        .find(|(country, _)| isin.starts_with(country))
        .map(|(_, code)| *code);
    let mut kept: Vec<Candidate> = EXCHANGES
        .iter()
        .filter_map(|&(exch_code, label, suffix)| {
            let ticker = listings
                .iter()
                .filter(|listing| listing.exch_code.as_deref() == Some(exch_code))
                .find_map(|listing| listing.ticker.as_deref())?;
            Some(Candidate {
                exch_code,
                label,
                symbol: format!("{}{suffix}", ticker.replace(['/', ' '], "-")),
            })
        })
        .collect();
    // Stable: the others keep the order of preference.
    kept.sort_by_key(|candidate| Some(candidate.exch_code) != home);
    kept
}

impl Market {
    /// Finds the chart sources of the instruments that have none.
    /// Returns whether some were found.
    pub async fn resolve(&self, isins: &[String]) -> Result<bool, AppError> {
        // Also keeps two callers from searching the same instrument at once.
        let mut unresolved = self.unresolved.lock().await;
        let wanted = isins.to_vec();
        let missing = self
            .db
            .call(move |conn| {
                let mut missing = Vec::new();
                for isin in wanted {
                    if repo::sources(conn, &isin)?.is_empty() {
                        if let Some(instrument) = repo::instrument_get(conn, &isin)? {
                            missing.push(instrument);
                        }
                    }
                }
                Ok(missing)
            })
            .await?;

        let mut found = false;
        let mut listed = Vec::new();
        for instrument in missing {
            if unresolved.contains(&instrument.isin) {
                continue;
            }
            if instrument.kind == "CRYPTO" {
                // Needs the symbol given by the instrument sheet.
                let Some(symbol) = instrument.tr_symbol else {
                    continue;
                };
                match self.crypto_source(&symbol).await? {
                    Some(source) => {
                        self.save_sources(&instrument.isin, vec![source]).await?;
                        found = true;
                    }
                    None => {
                        unresolved.insert(instrument.isin);
                    }
                }
            } else {
                listed.push(instrument.isin);
            }
        }

        for batch in listed.chunks(BATCH_SIZE) {
            let mappings = self.map_isins(batch).await?;
            for (isin, mapping) in batch.iter().zip(mappings) {
                match self.checked_sources(candidates(isin, &mapping.data)).await {
                    Ok(sources) if !sources.is_empty() => {
                        self.save_sources(isin, sources).await?;
                        found = true;
                    }
                    // No exchange answers: not asked again before the next start.
                    Ok(_) => {
                        if mapping.error.is_none() {
                            unresolved.insert(isin.clone());
                        }
                    }
                    // Nothing can be concluded: tried again later.
                    Err(Failure::Unavailable(_) | Failure::Refused(_)) => {}
                }
            }
        }
        Ok(found)
    }

    /// Forgets the sources of an instrument and searches them again.
    pub async fn resolve_again(&self, isin: &str) -> Result<(), AppError> {
        self.unresolved.lock().await.remove(isin);
        self.save_sources(isin, Vec::new()).await?;
        self.resolve(&[isin.to_owned()]).await?;
        Ok(())
    }

    /// Drops the first candidates Yahoo has no price for.
    async fn checked_sources(&self, candidates: Vec<Candidate>) -> Result<Vec<SourceRow>, Failure> {
        let now = Utc::now().timestamp();
        for (position, candidate) in candidates.iter().enumerate() {
            let check = self
                .yahoo_history(
                    &candidate.symbol,
                    Interval::D1,
                    now - CHECK_DAYS * 86_400,
                    now,
                )
                .await;
            match check {
                Ok(history) => {
                    let mut currency = history.currency;
                    return Ok((0..)
                        .zip(&candidates[position..])
                        .map(|(rank, candidate)| SourceRow {
                            source: YAHOO.into(),
                            symbol: candidate.symbol.clone(),
                            exch_code: Some(candidate.exch_code.into()),
                            label: candidate.label.into(),
                            // Only the checked symbol has a known currency.
                            currency: currency.take(),
                            rank,
                        })
                        .collect());
                }
                Err(Failure::Refused(_)) => {}
                Err(failure) => return Err(failure),
            }
        }
        Ok(Vec::new())
    }

    /// Binance in euros, else Yahoo in euros for the coins Binance only quotes in dollars.
    async fn crypto_source(&self, tr_symbol: &str) -> Result<Option<SourceRow>, AppError> {
        let symbol = format!("{tr_symbol}EUR");
        match self.binance_lists(&symbol).await {
            Ok(true) => {
                return Ok(Some(SourceRow {
                    source: BINANCE.into(),
                    symbol,
                    exch_code: None,
                    label: CRYPTO_LABEL.into(),
                    currency: Some("EUR".into()),
                    rank: 0,
                }))
            }
            Ok(false) => {}
            // The failure is recorded; the instrument has no chart.
            Err(_) => return Ok(None),
        }
        let symbol = format!("{tr_symbol}-EUR");
        let now = Utc::now().timestamp();
        let check = self
            .yahoo_history(&symbol, Interval::D1, now - CHECK_DAYS * 86_400, now)
            .await;
        Ok(match check {
            Ok(history) if history.currency.as_deref() == Some("EUR") => Some(SourceRow {
                source: YAHOO.into(),
                symbol,
                exch_code: None,
                label: CRYPTO_YAHOO_LABEL.into(),
                currency: history.currency,
                rank: 0,
            }),
            _ => None,
        })
    }

    async fn save_sources(&self, isin: &str, sources: Vec<SourceRow>) -> Result<(), AppError> {
        let isin = isin.to_owned();
        self.db
            .call(move |conn| repo::sources_replace(conn, &isin, &sources))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::openfigi::parse;

    fn first(isin: &str, listings: &str) -> Candidate {
        let answer = format!(r#"[{{"data":[{listings}]}}]"#);
        let mapping = parse(&answer).unwrap().remove(0);
        candidates(isin, &mapping.data).remove(0)
    }

    fn listing(exch_code: &str, ticker: &str) -> String {
        format!(
            r#"{{"ticker":"{ticker}","exchCode":"{exch_code}","name":"X","securityType":"Common Stock"}}"#
        )
    }

    #[test]
    fn takes_the_exchange_of_the_country() {
        let listings = [listing("GY", "TOTB"), listing("FP", "TTE")].join(",");
        let main = first("FR0000120271", &listings);
        assert_eq!(main.symbol, "TTE.PA");
        assert_eq!(main.label, "Euronext Paris");
    }

    #[test]
    fn follows_the_order_of_preference_for_other_countries() {
        let listings = [listing("LN", "SWDA"), listing("NA", "IWDA")].join(",");
        assert_eq!(first("IE00B4L5Y983", &listings).symbol, "IWDA.AS");
    }

    #[test]
    fn keeps_american_tickers_without_a_suffix() {
        let apple = first("US0378331005", &listing("US", "AAPL"));
        assert_eq!(apple.symbol, "AAPL");
        let berkshire = first("US0846707026", &listing("US", "BRK/B"));
        assert_eq!(berkshire.symbol, "BRK-B");
    }

    #[test]
    fn ranks_every_kept_exchange_and_drops_the_others() {
        let listings = [
            listing("US", "AAA"),
            listing("XX", "BBB"),
            listing("SW", "CCC"),
            listing("GY", "DDD"),
        ]
        .join(",");
        let answer = format!(r#"[{{"data":[{listings}]}}]"#);
        let mapping = parse(&answer).unwrap().remove(0);
        let symbols: Vec<String> = candidates("CH0000000000", &mapping.data)
            .into_iter()
            .map(|c| c.symbol)
            .collect();
        assert_eq!(symbols, ["CCC.SW", "DDD.DE", "AAA"]);
    }
}
