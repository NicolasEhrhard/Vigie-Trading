//! Copies the account into the database and follows the live prices (§ 7.9).
//!
//! `broker` reads the connection through its connector, `market` follows the instruments;
//! this module plans them and holds what they share.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{interval_at, Instant, MissedTickBehavior};

use crate::alerts::{self, Triggered};
use crate::broker::catalogue;
use crate::broker::Connector;
use crate::db::{quotes as quotes_db, Db};
use crate::error::{AppError, ErrorLog};
use crate::market::Market;
use crate::tr::auth::TrSession;
use crate::tr::ws::Channel;

const PORTFOLIO_EVERY: Duration = Duration::from_secs(30 * 60);
const CLOSES_EVERY: Duration = Duration::from_secs(6 * 3600);
const PRICES_EVERY: Duration = Duration::from_millis(250);
pub(crate) const DEFAULT_EXCHANGE: &str = "LSX";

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
    /// A delayed price of the public market, for the brokers that give none.
    pub market: bool,
    /// The day of the move, when it is not today: the exchange has not opened since.
    pub session: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Done(Done),
    Prices(Vec<PriceUpdate>),
    Alert(Triggered),
    /// The results of an instrument changed.
    EventsUpdated(String),
    /// The state of a connection changed: what it holds, when it was read, or how it answers.
    ConnectionsChanged,
}

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

/// An `Emit` that tells nobody, for the tests.
#[cfg(test)]
pub(crate) fn silent() -> Emit {
    Arc::new(|_| {})
}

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
    /// The delayed prices of the public market, apart from those of Trade Republic.
    market: HashMap<String, LivePrice>,
}

/// Last Trade Republic price of each followed instrument, and last price of the public market of
/// what is held elsewhere.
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

    /// The price that values what `connection` holds: its own, or that of the market.
    pub fn of(&self, connection: &str, isin: &str) -> Option<LivePrice> {
        let prices = self.lock();
        if quotes_db::from_market(connection) {
            prices.market.get(isin).copied()
        } else {
            prices.latest.get(isin).copied()
        }
    }

    /// The price to show in the space of a connection, for an instrument it may not hold: for
    /// want of a price of the market, the one of Trade Republic.
    pub fn shown(&self, connection: Option<&str>, isin: &str) -> Option<LivePrice> {
        connection
            .and_then(|connection| self.of(connection, isin))
            .or_else(|| self.get(isin))
    }

    /// The day the move shown to a broker is that of, when it is an earlier one than `today`.
    /// Only for the delayed prices: before the opening they still tell the day before.
    pub fn past_session(
        &self,
        connection: Option<&str>,
        isin: &str,
        today: NaiveDate,
    ) -> Option<NaiveDate> {
        let connection = connection.filter(|connection| quotes_db::from_market(connection))?;
        self.of(connection, isin)?.day.filter(|day| *day < today)
    }

    /// The best price known, for an alert, which belongs to no broker.
    pub fn any(&self, isin: &str) -> Option<LivePrice> {
        let prices = self.lock();
        let live = prices.latest.get(isin).or_else(|| prices.market.get(isin));
        live.copied()
    }

    /// Returns whether the price changed.
    pub fn update_market(&self, isin: &str, price: LivePrice) -> bool {
        self.lock().market.insert(isin.to_owned(), price) != Some(price)
    }

    /// Forgets the prices of the market of the other instruments.
    pub fn keep_market(&self, wanted: impl Fn(&str) -> bool) {
        self.lock().market.retain(|isin, _| wanted(isin));
    }

    /// Forgets the prices of Trade Republic: its session is over. Those of the market stay.
    pub fn clear(&self) {
        let mut prices = self.lock();
        prices.latest.clear();
        prices.changed.clear();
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
                    market: false,
                    session: None,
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
    /// The user asks to read the positions and the operations again, now.
    Now,
}

/// Merges the requests to synchronise now: one asked while another waits or runs is that one.
#[derive(Clone, Default)]
pub struct NowGate(Arc<AtomicBool>);

impl NowGate {
    /// Whether the request must be sent: not when one is already waiting or running.
    pub fn ask(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }

    /// The synchronisation asked for just ended.
    fn done(&self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub struct Context {
    pub db: Db,
    /// The connection this synchronisation serves (`connections.id`), and its connector.
    pub connection: String,
    pub connector: Connector,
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
    now: NowGate,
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
    let positions = sync.portfolio().await;
    sync.watchlist().await;
    sync.sheets(&[]).await;
    sync.fund_details().await;
    sync.exchanges().await;
    sync.fundamentals();
    if sync.transactions().await && positions {
        sync.whole().await;
    }
    sync.follow_prices().await;
    sync.closes_aside();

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
                sync.now().await;
                sync.sheets(&[]).await;
                sync.fund_details().await;
                sync.exchanges().await;
                sync.fundamentals();
                sync.follow_prices().await;
            }
            _ = closes.tick() => sync.closes_aside(),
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
                Some(Request::Now) => {
                    sync.now().await;
                    now.done();
                }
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

mod broker;
pub mod leverage;
mod market;
pub mod quotes;

// The control of the quantities runs in `broker`; the photograph reads it from here.
#[cfg(test)]
pub(crate) use broker::quantity_gaps;
// What a connection writes after a read, which the connector of the tests reaches too.
#[cfg(test)]
pub(crate) use broker::{store_holdings, store_operations};
pub use market::read_sheet;

impl Synchroniser {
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
                        self.record(self.error_source(), topic, message).await;
                    }
                    other => self.record("APP", topic, &other.to_string()).await,
                }
                false
            }
        }
    }

    /// What the user asks to read again: the positions, then the operations.
    async fn now(&self) {
        let positions = self.portfolio().await;
        if self.transactions().await && positions {
            self.whole().await;
        }
    }

    /// The source the failures of the broker are written under (`app_errors.source`).
    fn error_source(&self) -> &'static str {
        catalogue::find(self.context.connector.broker()).map_or("APP", |entry| entry.error_source)
    }

    async fn record(&self, source: &str, topic: &str, message: &str) {
        self.context
            .errors
            .record_error(source, topic, message)
            .await;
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
    use crate::broker::fictif::{CASH_ACCOUNT, CONNECTION};
    use crate::broker::{account_id, Connector};
    use crate::db::repo;
    use crate::tr::ws::Kind;
    use reqwest_cookie_store::CookieStoreMutex;

    #[test]
    fn two_requests_close_together_make_one_and_a_later_one_makes_another() {
        let gate = NowGate::default();
        assert!(gate.ask());
        // Asked while the first waits or runs: it is that one.
        assert!(!gate.ask());
        assert!(!gate.ask());
        gate.done();
        assert!(gate.ask());
    }

    /// Reads the fictitious broker as the request does, with no network: the session is not
    /// authenticated, so the channels never connect.
    #[tokio::test]
    async fn the_request_now_reads_the_positions_then_the_operations() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let errors = ErrorLog::new(db.clone(), || {});
        let session = Arc::new(TrSession::new(
            reqwest::Client::new(),
            Arc::new(CookieStoreMutex::default()),
            db.clone(),
            errors.clone(),
        ));
        let channel = Channel::open(Kind::Main, Arc::clone(&session), errors.clone());
        let history = Channel::open(Kind::History, Arc::clone(&session), errors.clone());
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment)
                 VALUES(?1, ?2, 'Fictif', 'DEMO')",
                [CONNECTION, crate::broker::fictif::FICTIF],
            )?;
            let read = fictive_accounts();
            for account in &read {
                repo::account_save(conn, CONNECTION, account)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        let for_events = Arc::clone(&told);
        let emit: Emit = Arc::new(move |event| {
            for_events.lock().unwrap().push(format!("{event:?}"));
        });
        let context = Context {
            db: db.clone(),
            connection: CONNECTION.to_owned(),
            connector: Connector::Fictif,
            errors: errors.clone(),
            session,
            channel,
            prices: PriceBoard::default(),
            market: Arc::new(Market::new(db.clone(), errors).unwrap()),
            emit,
        };
        let sync = Synchroniser {
            context,
            history,
            tickers: HashMap::new(),
            displayed: None,
            tasks: JoinSet::new(),
        };
        sync.now().await;

        let told = told.lock().unwrap().clone();
        let position = |name: &str| told.iter().position(|event| event == name);
        let portfolio = position("Done(Portfolio)").expect("positions read");
        let transactions = position("Done(Transactions)").expect("operations read");
        assert!(portfolio < transactions, "{told:?}");
        // Each read stamps the connection, and says so; so does the whole of them.
        assert_eq!(
            told.iter().filter(|e| *e == "ConnectionsChanged").count(),
            3,
            "{told:?}"
        );
        let cash = account_id(CONNECTION, CASH_ACCOUNT);
        let (held, operations, stamp) = db
            .call(move |conn| {
                let held: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM broker_positions WHERE account_id = ?1",
                    [&cash],
                    |row| row.get(0),
                )?;
                let operations: i64 =
                    conn.query_row("SELECT COUNT(*) FROM transactions", [], |row| row.get(0))?;
                let stamp = crate::db::connections::list(conn)?
                    .into_iter()
                    .find(|row| row.id == CONNECTION)
                    .and_then(|row| row.last_sync_at);
                Ok((held, operations, stamp))
            })
            .await
            .unwrap();
        assert_eq!(held, 1);
        assert!(operations >= 2);
        assert!(stamp.is_some());
    }

    fn fictive_accounts() -> Vec<crate::broker::model::BrokerAccount> {
        use crate::broker::model::{AccountKind, BrokerAccount};
        use crate::broker::Family;
        let account = |id: &str, family| BrokerAccount {
            external_id: id.into(),
            kind: AccountKind::Cto,
            family,
            currency: "EUR".into(),
            label: id.into(),
        };
        vec![account(CASH_ACCOUNT, Family::Cash)]
    }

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
}
