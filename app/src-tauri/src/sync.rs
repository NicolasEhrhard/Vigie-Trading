//! Copies the account into the database and follows the live prices (§ 7.9).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Months, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{interval_at, Instant, MissedTickBehavior};

use crate::alerts::{self, Triggered};
use crate::db::{repo, Db};
use crate::domain::classify::Kind as OperationKind;
use crate::domain::lookthrough;
use crate::domain::positions::{position, quantities_differ, Movement};
use crate::error::{AppError, ErrorLog};
use crate::market::candles::Interval;
use crate::market::Market;
use crate::tr::auth::TrSession;
use crate::tr::export::{self, AccountIds};
use crate::tr::models::{
    self, AccountPairs, CompactPortfolio, Instrument, PriceHistory, Ticker, WatchEntry,
};
use crate::tr::topics;
use crate::tr::ws::{Channel, Subscription};
use crate::views::fiche::series_of;

const PORTFOLIO_EVERY: Duration = Duration::from_secs(30 * 60);
const CLOSES_EVERY: Duration = Duration::from_secs(6 * 3600);
const PRICES_EVERY: Duration = Duration::from_millis(250);
const SHEET_MAX_AGE_SECS: i64 = 7 * 86_400;
const HELD_WINDOW_MONTHS: u32 = 13;
const EXPORT_OVERLAP_SECS: i64 = 7 * 86_400;
/// Start of the first export: older than any account.
const FIRST_EXPORT_DAY: (i32, u32, u32) = (2019, 1, 1);
/// How long a quantity gap must last before it is reported: an order shows in the
/// positions at once, in the export of the operations only later.
const GAP_GRACE_SECS: i64 = 2 * 3600;
const GAPS_KEY: &str = "positions.gaps";
pub(crate) const DEFAULT_EXCHANGE: &str = "LSX";
pub const CRYPTO_ACCOUNT: &str = "CRYPTO";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Done {
    Portfolio,
    Transactions,
    Closes,
    Watchlist,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceUpdate {
    pub isin: String,
    pub price: f64,
    pub day_change_pct: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Done(Done),
    Prices(Vec<PriceUpdate>),
    Alert(Triggered),
    /// The results of an instrument changed.
    EventsUpdated(String),
}

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LivePrice {
    /// The last price to sell at: what a share is worth now.
    pub price: f64,
    pub previous_close: f64,
    /// Day of that last price (Paris calendar), when Trade Republic tells it.
    pub day: Option<NaiveDate>,
}

impl LivePrice {
    /// Move since the previous Trade Republic close, in percent.
    pub fn day_change_pct(&self) -> Option<f64> {
        (self.previous_close > 0.0).then(|| (self.price / self.previous_close - 1.0) * 100.0)
    }
}

#[derive(Default)]
struct Prices {
    latest: HashMap<String, LivePrice>,
    changed: HashSet<String>,
}

/// Last Trade Republic price of each followed instrument.
#[derive(Clone, Default)]
pub struct PriceBoard(Arc<Mutex<Prices>>);

impl PriceBoard {
    pub fn get(&self, isin: &str) -> Option<LivePrice> {
        self.lock().latest.get(isin).copied()
    }

    pub fn update(&self, isin: &str, price: LivePrice) {
        let mut prices = self.lock();
        if prices.latest.insert(isin.to_owned(), price) != Some(price) {
            prices.changed.insert(isin.to_owned());
        }
    }

    pub fn clear(&self) {
        *self.lock() = Prices::default();
    }

    /// The prices that changed since the last call.
    pub fn take_changes(&self) -> Vec<PriceUpdate> {
        let mut prices = self.lock();
        let changed: Vec<String> = prices.changed.drain().collect();
        changed
            .into_iter()
            .filter_map(|isin| {
                let live = *prices.latest.get(&isin)?;
                Some(PriceUpdate {
                    isin,
                    price: live.price,
                    day_change_pct: live.day_change_pct(),
                })
            })
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, Prices> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug, Clone)]
pub enum Request {
    /// The watch list was changed from the application.
    WatchlistChanged,
    /// This instrument is on screen: its price is followed too.
    Display(String),
    /// Instruments with an alert are followed too.
    AlertsChanged,
}

#[derive(Clone)]
pub struct Context {
    pub db: Db,
    pub errors: ErrorLog,
    pub session: Arc<TrSession>,
    pub channel: Channel,
    pub prices: PriceBoard,
    pub market: Arc<Market>,
    pub emit: Emit,
}

/// Runs for as long as the account is connected. Cancelled by dropping the future.
pub async fn run(
    context: Context,
    history: Channel,
    mut requests: mpsc::UnboundedReceiver<Request>,
) {
    // Dropping the set stops the price subscriptions with the synchronisation.
    let mut tasks = JoinSet::new();
    tasks.spawn(publish_prices(
        context.prices.clone(),
        Arc::clone(&context.emit),
    ));
    let mut sync = Synchroniser {
        context,
        history,
        tickers: HashMap::new(),
        displayed: None,
        tasks,
    };

    sync.accounts().await;
    sync.portfolio().await;
    sync.watchlist().await;
    sync.sheets(&[]).await;
    sync.fund_details().await;
    sync.exchanges().await;
    sync.fundamentals();
    sync.transactions().await;
    sync.closes().await;
    sync.follow_prices().await;

    let every = |period: Duration| {
        let mut interval = interval_at(Instant::now() + period, period);
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        interval
    };
    let mut portfolio = every(PORTFOLIO_EVERY);
    let mut closes = every(CLOSES_EVERY);
    loop {
        tokio::select! {
            _ = portfolio.tick() => {
                sync.portfolio().await;
                sync.transactions().await;
                sync.sheets(&[]).await;
                sync.fund_details().await;
                sync.exchanges().await;
                sync.fundamentals();
                sync.follow_prices().await;
            }
            _ = closes.tick() => sync.closes().await,
            request = requests.recv() => match request {
                Some(Request::WatchlistChanged) => {
                    sync.watchlist().await;
                    sync.sheets(&[]).await;
                    sync.fund_details().await;
                    sync.follow_prices().await;
                    sync.exchanges().await;
                    sync.fundamentals();
                }
                Some(Request::Display(isin)) => {
                    sync.displayed = Some(isin);
                    sync.follow_prices().await;
                }
                Some(Request::AlertsChanged) => sync.follow_prices().await,
                None => break,
            },
        }
    }
    sync.history.close();
}

struct Synchroniser {
    context: Context,
    history: Channel,
    tickers: HashMap<String, AbortHandle>,
    displayed: Option<String>,
    tasks: JoinSet<()>,
}

impl Synchroniser {
    async fn accounts(&self) {
        let result = async {
            let answer = topics::account_pairs(&self.context.channel).await?;
            let pairs: AccountPairs = models::read(answer)?;
            let mut accounts = Vec::new();
            for pair in pairs.accounts {
                match pair.product_type.as_str() {
                    "TAX_WRAPPER" => {
                        accounts.push((pair.securities_account_number, "PEA", "PEA"));
                    }
                    "DEFAULT" => {
                        accounts.push((pair.securities_account_number, "CTO", "CTO"));
                        accounts.push((CRYPTO_ACCOUNT.to_owned(), "CRYPTO", "Crypto"));
                    }
                    other => {
                        let message = format!("Type de compte inconnu : {other}");
                        self.record("APP", "accountPairs", &message).await;
                    }
                }
            }
            self.context
                .db
                .call(move |conn| {
                    for (id, kind, label) in &accounts {
                        repo::account_upsert(conn, id, kind, label)?;
                    }
                    Ok(())
                })
                .await
        }
        .await;
        self.report("accountPairs", result).await;
    }

    async fn portfolio(&self) {
        let result = self.read_portfolios().await;
        if self.report("compactPortfolioByType", result).await {
            (self.context.emit)(Event::Done(Done::Portfolio));
        }
    }

    async fn read_portfolios(&self) -> Result<(), AppError> {
        let accounts = self.context.db.call(|conn| repo::accounts(conn)).await?;
        for (id, kind) in accounts.iter().filter(|(_, kind)| kind != "CRYPTO") {
            let answer = topics::compact_portfolio_by_type(&self.context.channel, id).await?;
            let portfolio: CompactPortfolio = models::read(answer)?;
            let mut replaced = vec![id.clone()];
            // Cryptos are listed in the portfolio of the main account.
            if kind == "CTO" {
                replaced.push(CRYPTO_ACCOUNT.to_owned());
            }
            let mut rows = Vec::new();
            let mut instruments = Vec::new();
            for category in portfolio.categories {
                let account = if category.category_type == "cryptos" {
                    CRYPTO_ACCOUNT
                } else {
                    id.as_str()
                };
                for position in category.positions {
                    rows.push((account.to_owned(), position.isin.clone(), position.net_size));
                    instruments.push((
                        position.isin,
                        position.name,
                        models::instrument_kind(&position.instrument_type),
                    ));
                }
            }
            tracing::info!(kind = %kind, positions = rows.len(), "portfolio read");
            let now = Utc::now().timestamp();
            self.context
                .db
                .call(move |conn| {
                    for (isin, name, kind) in &instruments {
                        repo::instrument_seed(conn, isin, name, kind)?;
                    }
                    repo::positions_replace(conn, &replaced, &rows, now)
                })
                .await?;
        }
        Ok(())
    }

    async fn watchlist(&self) {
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
    async fn sheets(&self, others: &[String]) {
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
    async fn fund_details(&self) {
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
    async fn exchanges(&self) {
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
    fn fundamentals(&mut self) {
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

    async fn transactions(&self) {
        let result = self.read_transactions().await;
        if self.report("export", result).await {
            let check = self.check_positions().await;
            self.report("positions", check).await;
            (self.context.emit)(Event::Done(Done::Transactions));
        }
    }

    /// Reports the instruments whose computed quantity differs from Trade Republic's.
    async fn check_positions(&self) -> Result<(), AppError> {
        let now = Utc::now().timestamp();
        let gaps = self
            .context
            .db
            .call(move |conn| quantity_gaps(conn, now))
            .await?;
        for message in gaps {
            self.record("APP", "positions", &message).await;
        }
        Ok(())
    }

    async fn read_transactions(&self) -> Result<(), AppError> {
        let (accounts, last) = self
            .context
            .db
            .call(|conn| Ok((repo::accounts(conn)?, repo::last_transaction_ts(conn)?)))
            .await?;
        let mut ids = AccountIds::default();
        for (id, kind) in accounts {
            match kind.as_str() {
                "PEA" => ids.pea = Some(id),
                "CTO" => ids.cto = Some(id),
                _ => {}
            }
        }
        let today = Utc::now().with_timezone(&Paris).date_naive();
        let (year, month, day) = FIRST_EXPORT_DAY;
        let from = last
            .and_then(|ts| paris_day(ts - EXPORT_OVERLAP_SECS))
            .or_else(|| NaiveDate::from_ymd_opt(year, month, day))
            .unwrap_or(today);
        let csv = export::download(&self.context.session, from, today).await?;
        let mut parsed = export::parse_csv(&csv, &ids)?;
        for problem in parsed.problems.iter().take(10) {
            self.record("TRADE_REPUBLIC", "export", problem).await;
        }
        for unknown in &parsed.unknown_types {
            let message = format!("Type d'opération inconnu : {unknown}");
            self.record("APP", "classify", &message).await;
        }

        tracing::info!(
            %from,
            lines = parsed.operations.len(),
            unreadable = parsed.problems.len(),
            "operations exported"
        );

        // A crypto line may name only the ticker: its sheet is already known.
        let mut operations = std::mem::take(&mut parsed.operations);
        operations = self
            .context
            .db
            .call(move |conn| {
                for operation in operations.iter_mut().filter(|o| o.isin.is_none()) {
                    if let Some(symbol) = &operation.symbol {
                        operation.isin = repo::crypto_isin_by_symbol(conn, symbol)?;
                    }
                }
                repo::transactions_upsert(conn, &operations)?;
                Ok(operations)
            })
            .await?;
        let missing: HashSet<&str> = operations
            .iter()
            .filter(|o| o.kind != OperationKind::Ignore && o.isin.is_none())
            .filter_map(|o| o.symbol.as_deref())
            .collect();
        for symbol in missing {
            let message = format!("ISIN introuvable pour une opération sur {symbol}");
            self.record("APP", "export", &message).await;
        }
        Ok(())
    }

    async fn closes(&mut self) {
        let since = Utc::now()
            .checked_sub_months(Months::new(HELD_WINDOW_MONTHS))
            .map_or(0, |date| date.timestamp());
        let isins = self
            .context
            .db
            .call(move |conn| repo::isins_held_since(conn, since))
            .await;
        let isins = match isins {
            Ok(isins) => isins,
            Err(error) => {
                self.record("APP", "aggregateHistoryLight", &error.to_string())
                    .await;
                return;
            }
        };
        tracing::info!(instruments = isins.len(), "reading daily closes");
        // Instruments already sold need their sheet too, for their exchange.
        self.sheets(&isins).await;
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
    async fn follow_prices(&mut self) {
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

    /// Records a failure. Returns whether the step succeeded.
    async fn report(&self, topic: &str, result: Result<(), AppError>) -> bool {
        match result {
            Ok(()) => true,
            Err(error) => {
                match &error {
                    // Already recorded where they happened, or expected while offline.
                    AppError::Tr { .. }
                    | AppError::Http(_)
                    | AppError::Market { .. }
                    | AppError::NotConnected => {}
                    AppError::Invalid(message) => {
                        self.record("TRADE_REPUBLIC", topic, message).await;
                    }
                    other => self.record("APP", topic, &other.to_string()).await,
                }
                false
            }
        }
    }

    async fn record(&self, source: &str, topic: &str, message: &str) {
        self.context
            .errors
            .record_error(source, topic, message)
            .await;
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

/// A quantity gap, kept between synchronisations and between launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Gap {
    computed: f64,
    trade_republic: f64,
    /// Unix seconds: when these two quantities were first seen apart.
    since: i64,
    reported: bool,
}

/// The gaps seen at the last check, by account and ISIN.
type Gaps = BTreeMap<(String, String), Gap>;

/// Updates the kept gaps with those `found` now, as (computed, Trade Republic). Returns
/// the new gaps to keep, and those to report now: seen for `GAP_GRACE_SECS` at least,
/// and not reported yet. Other quantities on either side start the wait again.
fn follow_gaps(
    kept: &Gaps,
    found: BTreeMap<(String, String), (f64, f64)>,
    now: i64,
) -> (Gaps, Vec<(String, String)>) {
    let mut gaps = Gaps::new();
    let mut to_report = Vec::new();
    for (key, (computed, trade_republic)) in found {
        let mut gap = match kept.get(&key) {
            Some(gap)
                if !quantities_differ(gap.computed, computed)
                    && !quantities_differ(gap.trade_republic, trade_republic) =>
            {
                gap.clone()
            }
            _ => Gap {
                computed,
                trade_republic,
                since: now,
                reported: false,
            },
        };
        if !gap.reported && now - gap.since >= GAP_GRACE_SECS {
            gap.reported = true;
            to_report.push(key.clone());
        }
        gaps.insert(key, gap);
    }
    (gaps, to_report)
}

/// One message per instrument and account whose quantities have disagreed for a while,
/// once. Trade Republic shows a new position at once but its export only later: a gap
/// that soon closes is that delay, not a mistake.
pub(crate) fn quantity_gaps(conn: &Connection, now: i64) -> Result<Vec<String>, AppError> {
    let mut quantities: BTreeMap<(String, String), (Vec<Movement>, f64)> = BTreeMap::new();
    for (account, isin, movement) in repo::movements(conn)? {
        quantities
            .entry((account, isin))
            .or_default()
            .0
            .push(movement);
    }
    for row in repo::held(conn)? {
        quantities.entry((row.account_id, row.isin)).or_default().1 = row.qty;
    }
    let rounded = |qty: f64| (qty * 1e6).round() / 1e6;
    let found = quantities
        .into_iter()
        .map(|(key, (movements, trade_republic))| {
            (
                key,
                (rounded(position(&movements).qty), rounded(trade_republic)),
            )
        })
        .filter(|(_, (computed, trade_republic))| quantities_differ(*computed, *trade_republic))
        .collect();
    // Unreadable (written by another version): every gap waits again.
    let kept: Vec<((String, String), Gap)> = repo::setting_get(conn, GAPS_KEY)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let (gaps, to_report) = follow_gaps(&kept.into_iter().collect(), found, now);
    let json = serde_json::to_string(&gaps.iter().collect::<Vec<_>>())
        .map_err(|error| AppError::Invalid(error.to_string()))?;
    repo::setting_set(conn, GAPS_KEY, &json)?;
    let mut messages = Vec::new();
    for key in to_report {
        let gap = &gaps[&key];
        let isin = key.1;
        let name = repo::instrument_get(conn, &isin)?.map_or(isin, |row| row.name);
        messages.push(format!(
            "Écart de quantité sur {name} : calcul {}, Trade Republic {}",
            gap.computed, gap.trade_republic
        ));
    }
    Ok(messages)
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

/// Triggers the alerts reached by a price just received.
pub async fn check_alerts(db: &Db, errors: &ErrorLog, emit: &Emit, isin: &str, live: LivePrice) {
    let now = Utc::now().timestamp();
    let found = alerts::check_price(db, isin, live, now).await;
    send_alerts(errors, emit, found).await;
}

/// Tells of the alerts that triggered, or records why they could not be judged.
pub async fn send_alerts(errors: &ErrorLog, emit: &Emit, found: Result<Vec<Triggered>, AppError>) {
    match found {
        Ok(triggered) => {
            for alert in triggered {
                emit(Event::Alert(alert));
            }
        }
        Err(error) => {
            errors
                .record_error("APP", "alerts", &error.to_string())
                .await;
        }
    }
}

/// Sends the changed prices to the screen, at most every 250 ms.
async fn publish_prices(prices: PriceBoard, emit: Emit) {
    let mut interval = tokio::time::interval(PRICES_EVERY);
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut received = false;
    loop {
        interval.tick().await;
        let changes = prices.take_changes();
        if !changes.is_empty() {
            if !received {
                received = true;
                tracing::info!(instruments = changes.len(), "live prices received");
            }
            emit(Event::Prices(changes));
        }
    }
}

fn paris_day(ts: i64) -> Option<NaiveDate> {
    Some(
        DateTime::from_timestamp(ts, 0)?
            .with_timezone(&Paris)
            .date_naive(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_the_prices_that_changed() {
        let board = PriceBoard::default();
        let price = LivePrice {
            price: 110.0,
            previous_close: 100.0,
            day: None,
        };
        board.update("FR0000120271", price);
        let changes = board.take_changes();
        assert_eq!(changes.len(), 1);
        assert!((changes[0].day_change_pct.unwrap() - 10.0).abs() < 1e-9);
        board.update("FR0000120271", price);
        assert!(board.take_changes().is_empty());
        assert_eq!(board.get("FR0000120271"), Some(price));
    }

    fn found(computed: f64, trade_republic: f64) -> BTreeMap<(String, String), (f64, f64)> {
        BTreeMap::from([(
            ("CTO".into(), "IE000TZ4SIN6".into()),
            (computed, trade_republic),
        )])
    }

    #[test]
    fn reports_a_gap_once_after_it_lasted() {
        let start = 1_000_000;
        let (kept, reported) = follow_gaps(&Gaps::new(), found(640.0, 720.0), start);
        assert!(reported.is_empty());
        let (kept, reported) = follow_gaps(&kept, found(640.0, 720.0), start + 3600);
        assert!(reported.is_empty());
        let (kept, reported) = follow_gaps(&kept, found(640.0, 720.0), start + GAP_GRACE_SECS);
        assert_eq!(reported.len(), 1);
        let (_, reported) = follow_gaps(&kept, found(640.0, 720.0), start + 3 * GAP_GRACE_SECS);
        assert!(reported.is_empty());
    }

    #[test]
    fn forgets_a_gap_that_closed_and_waits_again_when_it_changes() {
        let start = 1_000_000;
        let (kept, _) = follow_gaps(&Gaps::new(), found(640.0, 720.0), start);
        // The purchase reached the export: nothing is kept any more.
        let (closed, _) = follow_gaps(&kept, BTreeMap::new(), start + 600);
        assert!(closed.is_empty());
        // Another order before the export: the wait starts again.
        let (kept, _) = follow_gaps(&kept, found(640.0, 800.0), start + 3600);
        let (_, reported) = follow_gaps(&kept, found(640.0, 800.0), start + GAP_GRACE_SECS);
        assert!(reported.is_empty());
        let (_, reported) = follow_gaps(&kept, found(640.0, 800.0), start + 3600 + GAP_GRACE_SECS);
        assert_eq!(reported.len(), 1);
    }

    #[test]
    fn keeps_the_gaps_between_launches() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT);")
            .unwrap();
        let (gaps, _) = follow_gaps(&Gaps::new(), found(640.0, 720.0), 5);
        let json = serde_json::to_string(&gaps.iter().collect::<Vec<_>>()).unwrap();
        repo::setting_set(&conn, GAPS_KEY, &json).unwrap();
        let read: Vec<((String, String), Gap)> =
            serde_json::from_str(&repo::setting_get(&conn, GAPS_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(read.into_iter().collect::<Gaps>(), gaps);
    }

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
