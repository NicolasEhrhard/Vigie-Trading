//! The search of Trade Republic, when it is connected, and OpenFIGI. Only symbols, names and
//! ISINs leave the computer: never a quantity or an amount.

use crate::error::AppError;
use crate::market::openfigi::Mapping;
use crate::market::Market;
use crate::tr::models::{self, SearchAnswer};
use crate::tr::topics;
use crate::tr::ws::Channel;

use super::matching::{Candidate, Sources};

pub struct Online<'a> {
    /// `None` without a session of Trade Republic.
    pub channel: Option<&'a Channel>,
    pub market: &'a Market,
}

impl Sources for Online<'_> {
    async fn search(&self, text: &str) -> Result<Vec<Candidate>, AppError> {
        let channel = self.channel.ok_or(AppError::NotConnected)?;
        let answer: SearchAnswer = models::read(topics::neon_search(channel, text).await?)?;
        let results = answer.results.into_iter().map(|result| Candidate {
            isin: result.isin,
            name: result.name,
        });
        Ok(results.collect())
    }

    async fn listings(&self, isins: &[String]) -> Result<Vec<Mapping>, AppError> {
        self.market.map_isins(isins).await
    }
}
