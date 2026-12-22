//! The search of Trade Republic, when it is connected, the one of TradingView, and OpenFIGI. Only
//! symbols, names and ISINs leave the computer: never a quantity or an amount.

use crate::error::AppError;
use crate::market::openfigi::Mapping;
use crate::market::tradingview::{self, Hit};
use crate::market::Market;
use crate::tr::models::{self, SearchAnswer};
use crate::tr::topics;
use crate::tr::ws::Channel;

use super::matching::{listed_as, Candidate, Sources};

pub struct Online<'a> {
    /// `None` without a session of Trade Republic.
    pub channel: Option<&'a Channel>,
    pub market: &'a Market,
}

impl Online<'_> {
    async fn trade_republic(&self, text: &str) -> Result<Vec<Candidate>, AppError> {
        let Some(channel) = self.channel else {
            return Ok(Vec::new());
        };
        let answer: SearchAnswer = models::read(topics::neon_search(channel, text).await?)?;
        let results = answer.results.into_iter().map(|result| Candidate {
            isin: result.isin,
            name: result.name,
        });
        Ok(results.collect())
    }
}

/// The titles among the listings found, once each. Those listed under `text` on the exchange of
/// the symbol of XTB come first: the same letters are another company elsewhere.
fn titles_among(mut hits: Vec<Hit>, code: &str, text: &str) -> Vec<Candidate> {
    hits.sort_by_key(|hit| !listed_as(code, text, &hit.symbol, &hit.source_id, &hit.country));
    tradingview::titles(hits)
        .into_iter()
        .filter_map(|hit| {
            Some(Candidate {
                isin: hit.isin?,
                name: hit.description,
            })
        })
        .collect()
}

/// What each source found, one after the other so that neither hides the other among the first.
fn alternate(first: Vec<Candidate>, second: Vec<Candidate>) -> Vec<Candidate> {
    let mut first = first.into_iter();
    let mut second = second.into_iter();
    let mut all: Vec<Candidate> = Vec::new();
    loop {
        let pair = [first.next(), second.next()];
        if pair.iter().all(Option::is_none) {
            return all;
        }
        for candidate in pair.into_iter().flatten() {
            if !all.iter().any(|c| c.isin == candidate.isin) {
                all.push(candidate);
            }
        }
    }
}

impl Sources for Online<'_> {
    async fn search(&self, code: &str, text: &str) -> Result<Vec<Candidate>, AppError> {
        let (ours, theirs) =
            tokio::join!(self.trade_republic(text), self.market.search_symbols(text));
        let theirs = theirs.map(|hits| titles_among(hits, code, text));
        match (ours, theirs) {
            (Ok(ours), Ok(theirs)) => Ok(alternate(ours, theirs)),
            // One source alone is enough when it found something; else more may be found later.
            (Ok(found), Err(error)) | (Err(error), Ok(found)) if found.is_empty() => Err(error),
            (Ok(found), Err(_)) | (Err(_), Ok(found)) => Ok(found),
            (Err(error), Err(_)) => Err(error),
        }
    }

    async fn listings(&self, isins: &[String]) -> Result<Vec<Mapping>, AppError> {
        self.market.map_isins(isins).await
    }
}

#[cfg(test)]
mod tests;
