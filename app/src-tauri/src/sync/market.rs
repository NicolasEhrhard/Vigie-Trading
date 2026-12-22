//! The market side of the synchronisation: the sheets of the instruments, the details of the
//! funds, the exchanges, the fundamentals, the daily closes and the follow of the prices.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{Months, Utc};
use rusqlite::Connection;
use tokio::task::JoinSet;

use super::{
    check_alerts, paris_day, Context, Done, Event, LivePrice, Synchroniser, DEFAULT_EXCHANGE,
};
use crate::db::{repo, Db};
use crate::domain::lookthrough;
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::tr::models::{self, Instrument, PriceHistory, Ticker, WatchEntry};
use crate::tr::topics;
use crate::tr::ws::{Channel, Subscription};
use crate::views::fiche::series_of;

const SHEET_MAX_AGE_SECS: i64 = 7 * 86_400;
const HELD_WINDOW_MONTHS: u32 = 13;

impl Synchroniser {
    pub(super) async fn watchlist(&self) {
        let result = async {
            let answer = topics::watchlist(&self.context.channel).await?;
            let entries: Vec<WatchEntry> = models::read(answer)?;
            let isins: Vec<String> = entries.into_iter().map(|e| e.instrument_id).collect();
            tracing::info!(instruments = isins.len(), "watch list read");
            self.context
                .db
                .call(move |conn| repo::watchlist_replace(conn, &isins))
                .await
        }
        .await;
        if self.report("watchlist", result).await {
            (self.context.emit)(Event::Done(Done::Watchlist));
        }
    }

    /// Reads the sheet of every tracked instrument, and of `others`, when it is too old.
    pub(super) async fn sheets(&self, others: &[String]) {
        let others = others.to_vec();
        let limit = Utc::now().timestamp() - SHEET_MAX_AGE_SECS;
        let stale = self
            .context
            .db
            .call(move |conn| {
                let mut isins = repo::tracked_isins(conn)?;
                isins.extend(others);
                isins.sort();
                isins.dedup();
                stale_sheets(conn, isins, limit)
            })
            .await;
        let stale = match stale {
            Ok(stale) => stale,
            Err(error) => {
                self.record("APP", "instrument", &error.to_string()).await;
                return;
            }
        };
        tracing::info!(instruments = stale.len(), "reading instrument sheets");
        let mut read = false;
        for isin in stale {
            let result = read_sheet(&self.context.channel, &self.context.db, &isin).await;
            read |= self.report("instrument", result).await;
        }
        if read {
            (self.context.emit)(Event::Done(Done::Watchlist));
        }
    }

    /// Reads what the tracked funds are made of, when it is too old.
    pub(super) async fn fund_details(&self) {
        let limit = Utc::now().timestamp() - SHEET_MAX_AGE_SECS;
        let stale = self
            .context
            .db
            .call(move |conn| stale_funds(conn, repo::tracked_isins(conn)?, limit))
            .await;
        let mut stale = match stale {
            Ok(stale) => stale,
            Err(error) => {
                self.record("APP", "etfDetails", &error.to_string()).await;
                return;
            }
        };
        // A fund already read without countries may need the physical one of its index.
        let references = self
            .context
            .db
            .call(move |conn| missing_references(conn, repo::tracked_isins(conn)?, limit))
            .await;
        match references {
            Ok(references) => {
                for reference in references {
                    if !stale.contains(&reference) {
                        stale.insert(0, reference);
                    }
                }
            }
            Err(error) => self.record("APP", "etfDetails", &error.to_string()).await,
        }
        let mut read = false;
        // The list may grow: a fund without countries can need the one of reference.
        while let Some(isin) = stale.pop() {
            let result = async {
                let answer = topics::etf_details(&self.context.channel, &isin).await?;
                let json = answer.to_string();
                let reference = lookthrough::fund_countries(&json)
                    .is_none()
                    .then(|| lookthrough::reference_fund(&json))
                    .flatten();
                let isin = isin.clone();
                let now = Utc::now().timestamp();
                self.context
                    .db
                    .call(move |conn| {
                        repo::market_document_save(conn, "TR", &isin, "etfDetails", &json, now)?;
                        Ok(match reference {
                            Some(reference)
                                if repo::fund_details(conn, reference)?
                                    .is_none_or(|(_, at)| at < limit) =>
                            {
                                Some(reference.to_owned())
                            }
                            _ => None,
                        })
                    })
                    .await
            }
            .await;
            match result {
                Ok(reference) => {
                    read = true;
                    if let Some(reference) = reference.filter(|isin| !stale.contains(isin)) {
                        stale.insert(0, reference);
                    }
                }
                Err(error) => {
                    self.report("etfDetails", Err(error)).await;
                }
            }
        }
        if read {
            (self.context.emit)(Event::Done(Done::Watchlist));
        }
    }

    /// Finds the exchanges of the tracked instruments and completes the daily candles
    /// shown in the list.
    pub(super) async fn exchanges(&self) {
        let result = async {
            let isins = self
                .context
                .db
                .call(|conn| {
                    let mut isins = repo::tracked_isins(conn)?;
                    isins.extend(repo::alert_isins(conn)?);
                    isins.sort();
                    isins.dedup();
                    Ok(isins)
                })
                .await?;
            self.context.market.resolve(&isins).await?;
            let sources = self
                .context
                .db
                .call(move |conn| {
                    let alerted = repo::alert_isins(conn)?;
                    let mut sources = Vec::new();
                    for isin in isins {
                        if let Some(main) = repo::sources(conn, &isin)?.into_iter().next() {
                            sources.push((main.source, main.symbol));
                        }
                        // The alerts read the exchange chosen for the chart.
                        if alerted.contains(&isin) {
                            if let Some(series) = series_of(conn, &isin)? {
                                sources.push((series.source, series.symbol));
                            }
                        }
                    }
                    sources.sort();
                    sources.dedup();
                    Ok(sources)
                })
                .await?;
            tracing::info!(instruments = sources.len(), "completing daily candles");
            for (source, symbol) in sources {
                // A failure is recorded by the call itself; the others go on.
                let _ = self
                    .context
                    .market
                    .refresh(&source, &symbol, Interval::D1, false)
                    .await;
            }
            Ok(())
        }
        .await;
        if self.report("mapping", result).await {
            (self.context.emit)(Event::Done(Done::Watchlist));
        }
    }

    /// Asks Yahoo about the held and followed instruments, in the background: each at
    /// most once a day.
    pub(super) fn fundamentals(&mut self) {
        let db = self.context.db.clone();
        let errors = self.context.errors.clone();
        let market = Arc::clone(&self.context.market);
        let emit = Arc::clone(&self.context.emit);
        self.tasks.spawn(async move {
            let result = async {
                for isin in db.call(|conn| repo::tracked_isins(conn)).await? {
                    if market.update_fundamentals(&isin).await? {
                        emit(Event::EventsUpdated(isin));
                    }
                }
                Ok::<_, AppError>(())
            }
            .await;
            if let Err(error) = result {
                errors
                    .record_error("APP", "fundamentals", &error.to_string())
                    .await;
            }
        });
    }

    /// Reads the closes beside the rest: an instrument that Trade Republic does not answer about
    /// takes twenty seconds, and must hold neither the live prices nor « Synchroniser maintenant ».
    pub(super) fn closes_aside(&mut self) {
        let aside = Synchroniser {
            context: self.context.clone(),
            history: self.history.clone(),
            tickers: HashMap::new(),
            displayed: None,
            tasks: JoinSet::new(),
        };
        self.tasks.spawn(async move { aside.closes().await });
    }

    async fn closes(&self) {
        let since = Utc::now()
            .checked_sub_months(Months::new(HELD_WINDOW_MONTHS))
            .map_or(0, |date| date.timestamp());
        let connection = self.context.connection.clone();
        let isins = self
            .context
            .db
            .call(move |conn| {
                Ok((
                    repo::isins_held_since(conn, None, since)?,
                    repo::isins_held_since(conn, Some(&connection), since)?,
                ))
            })
            .await;
        let (every, isins) = match isins {
            Ok(isins) => isins,
            Err(error) => {
                self.record("APP", "aggregateHistoryLight", &error.to_string())
                    .await;
                return;
            }
        };
        tracing::info!(instruments = isins.len(), "reading daily closes");
        // Instruments already sold need their sheet too, for their exchange.
        self.sheets(&every).await;
        // The other brokers take their closes from the public market: theirs are not asked here,
        // where some of their instruments are not even listed.
        let mut read = false;
        for isin in isins {
            let result = self.closes_of(&isin).await;
            read |= self.report("aggregateHistoryLight", result).await;
        }
        if read {
            (self.context.emit)(Event::Done(Done::Closes));
        }
    }

    async fn closes_of(&self, isin: &str) -> Result<(), AppError> {
        let exchange = self.exchange_of(isin).await?;
        let answer = topics::aggregate_history_light(&self.history, isin, &exchange).await?;
        let history: PriceHistory = models::read(answer)?;
        let closes: Vec<(String, f64)> = history
            .aggregates
            .iter()
            .filter_map(|point| {
                let day = paris_day(point.time.div_euclid(1000))?;
                Some((day.to_string(), point.close))
            })
            .collect();
        let isin = isin.to_owned();
        self.context
            .db
            .call(move |conn| repo::closes_upsert(conn, &isin, &closes))
            .await
    }

    async fn exchange_of(&self, isin: &str) -> Result<String, AppError> {
        let isin = isin.to_owned();
        let row = self
            .context
            .db
            .call(move |conn| repo::instrument_get(conn, &isin))
            .await?;
        Ok(row
            .and_then(|row| row.tr_exchange)
            .unwrap_or_else(|| DEFAULT_EXCHANGE.into()))
    }

    /// Subscribes to the price of every tracked instrument and drops the others.
    pub(super) async fn follow_prices(&mut self) {
        let followed = self.context.db.call(|conn| {
            let mut isins = repo::tracked_isins(conn)?;
            isins.extend(repo::alert_isins(conn)?);
            isins.sort();
            isins.dedup();
            Ok(isins)
        });
        let mut isins = match followed.await {
            Ok(isins) => isins,
            Err(error) => {
                self.record("APP", "ticker", &error.to_string()).await;
                return;
            }
        };
        if let Some(displayed) = &self.displayed {
            if !isins.contains(displayed) {
                isins.push(displayed.clone());
            }
        }
        tracing::info!(instruments = isins.len(), "following prices");
        self.tickers.retain(|isin, task| {
            let wanted = isins.contains(isin);
            if !wanted {
                task.abort();
            }
            wanted && !task.is_finished()
        });
        for isin in isins {
            if self.tickers.contains_key(&isin) {
                continue;
            }
            let exchange = match self.exchange_of(&isin).await {
                Ok(exchange) => exchange,
                Err(error) => {
                    self.record("APP", "ticker", &error.to_string()).await;
                    continue;
                }
            };
            let subscription = topics::ticker(&self.context.channel, &isin, &exchange);
            let task = self.tasks.spawn(follow_ticker(
                isin.clone(),
                subscription,
                self.context.clone(),
            ));
            self.tickers.insert(isin, task);
        }
    }
}

/// The instruments whose sheet is to be read: older than `limit`, or never kept. A sheet
/// read without being kept (by an older version) carries no sector and no country.
fn stale_sheets(
    conn: &Connection,
    isins: Vec<String>,
    limit: i64,
) -> Result<Vec<String>, AppError> {
    let mut stale = Vec::new();
    for isin in isins {
        let fresh = repo::instrument_get(conn, &isin)?.is_some_and(|row| row.updated_at >= limit)
            && repo::document_get(conn, &isin, "instrument")?.is_some();
        if !fresh {
            stale.push(isin);
        }
    }
    Ok(stale)
}

/// The funds among `isins` whose content was never read, or before `limit`.
fn stale_funds(conn: &Connection, isins: Vec<String>, limit: i64) -> Result<Vec<String>, AppError> {
    let mut stale = Vec::new();
    for isin in isins {
        let fund = repo::instrument_get(conn, &isin)?.is_some_and(|row| row.kind == "ETF");
        if fund && repo::fund_details(conn, &isin)?.is_none_or(|(_, at)| at < limit) {
            stale.push(isin);
        }
    }
    Ok(stale)
}

/// The physical funds to read for the tracked funds kept without countries, when theirs
/// are missing or too old.
fn missing_references(
    conn: &Connection,
    isins: Vec<String>,
    limit: i64,
) -> Result<Vec<String>, AppError> {
    let mut missing = Vec::new();
    for isin in isins {
        let Some((json, _)) = repo::fund_details(conn, &isin)? else {
            continue;
        };
        if lookthrough::fund_countries(&json).is_some() {
            continue;
        }
        let Some(reference) = lookthrough::reference_fund(&json) else {
            continue;
        };
        let reference = reference.to_owned();
        if !missing.contains(&reference)
            && repo::fund_details(conn, &reference)?.is_none_or(|(_, at)| at < limit)
        {
            missing.push(reference);
        }
    }
    Ok(missing)
}

/// Reads the sheet of an instrument and saves it.
pub async fn read_sheet(channel: &Channel, db: &Db, isin: &str) -> Result<(), AppError> {
    let answer = topics::instrument(channel, isin).await?;
    // Kept as received: the instrument sheet of the screen reads more of it later.
    let raw = answer.to_string();
    let sheet: Instrument = models::read(answer)?;
    let now = Utc::now().timestamp();
    let row = repo::InstrumentRow {
        isin: isin.to_owned(),
        kind: models::instrument_kind(&sheet.type_id).to_owned(),
        pea_eligible: sheet.pea_eligible(),
        tr_exchange: sheet.exchange_ids.first().cloned(),
        tr_symbol: sheet.home_symbol,
        name: sheet.short_name,
        updated_at: now,
    };
    let tags: Vec<(String, String, String)> = sheet
        .tags
        .into_iter()
        .map(|tag| (tag.kind, tag.id, tag.name))
        .collect();
    db.call(move |conn| {
        repo::instrument_save(conn, &row)?;
        repo::document_save(conn, &row.isin, "instrument", &raw, now)?;
        repo::tags_replace(conn, &row.isin, &tags)
    })
    .await
}

async fn follow_ticker(isin: String, mut subscription: Subscription, context: Context) {
    let mut reported = false;
    // A refused subscription ends the stream; the channel has recorded why.
    while let Some(Ok(answer)) = subscription.next().await {
        match models::read::<Ticker>(answer) {
            Ok(ticker) => {
                let live = LivePrice {
                    price: ticker.last.price,
                    previous_close: ticker.pre.price,
                    day: (ticker.last.time > 0)
                        .then(|| paris_day(ticker.last.time.div_euclid(1000)))
                        .flatten(),
                };
                context.prices.update(&isin, live);
                check_alerts(&context.db, &context.errors, &context.emit, &isin, live).await;
            }
            Err(error) if !reported => {
                reported = true;
                context
                    .errors
                    .record_error("TRADE_REPUBLIC", "ticker", &format!("{isin} : {error}"))
                    .await;
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_again_a_sheet_that_was_never_kept() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE instruments(isin TEXT PRIMARY KEY, name TEXT, kind TEXT,
                 tr_exchange TEXT, tr_symbol TEXT, pea_eligible INTEGER, updated_at INTEGER);
             CREATE TABLE tr_documents(isin TEXT, topic TEXT, json TEXT, fetched_at INTEGER);
             INSERT INTO instruments VALUES('KEPT', 'A', 'STOCK', NULL, NULL, NULL, 200),
                 ('BARE', 'B', 'STOCK', NULL, NULL, NULL, 200),
                 ('OLD', 'C', 'STOCK', NULL, NULL, NULL, 50);
             INSERT INTO tr_documents VALUES('KEPT', 'instrument', '{}', 200),
                 ('OLD', 'instrument', '{}', 50);",
        )
        .unwrap();
        let isins = ["KEPT", "BARE", "OLD"].map(str::to_owned).to_vec();
        assert_eq!(stale_sheets(&conn, isins, 100).unwrap(), ["BARE", "OLD"]);
    }
}
