use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use reqwest_cookie_store::CookieStoreMutex;
use serde::Serialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::ai::claude_code::ClaudeCode;
use crate::ai::Claude;
use crate::alerts;
use crate::broker::catalogue::TRADE_REPUBLIC_CONNECTION;
use crate::broker::{catalogue, Connector};
use crate::db::Db;
use crate::error::{AppError, ErrorLog};
use crate::market::candles::Displayed;
use crate::market::Market;
use crate::sync::{self, Context, Emit, PriceBoard, Request};
use crate::tr::auth::TrSession;
use crate::tr::ws::{Channel, Kind};

/// Folder under `%APPDATA%` holding the database and the logs.
pub const APP_DIR_NAME: &str = "mon-suivi";
const DATABASE_FILE: &str = "mon-suivi.db";
/// The folder in which Claude Code is started; it stays empty.
const CLAUDE_CODE_DIR: &str = "claude-code";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    LoggedOut,
    WaitingConfirmation,
    NeedsAuthenticatorCode,
    Connected,
    Reconnecting,
}

/// The searches of headlines: those in progress, and when each was last tried.
#[derive(Default)]
pub struct NewsRequests {
    pub running: HashSet<String>,
    pub tried: HashMap<String, i64>,
}

/// What exists only while the account is connected.
struct Live {
    channel: Channel,
    /// Price history, opened on demand.
    history: Channel,
    synchronisation: JoinHandle<()>,
    requests: mpsc::UnboundedSender<Request>,
}

/// The connections that are alive, by identifier (PLAN-7 § 2): one per broker account that is
/// connected. Only `tr` exists at this stage. The registry knows nothing of what it holds, so
/// that its rules (one per identifier, opened once, closed by the one who takes it) are tested
/// without a network.
struct Connections<T = Live> {
    alive: Mutex<HashMap<String, T>>,
}

impl<T> Default for Connections<T> {
    fn default() -> Self {
        Self {
            alive: Mutex::default(),
        }
    }
}

impl<T> Connections<T> {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, T>> {
        self.alive.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads a live connection, if there is one under this identifier.
    fn with<R>(&self, id: &str, read: impl FnOnce(&T) -> R) -> Option<R> {
        self.lock().get(id).map(read)
    }

    /// Opens the connection unless one is already alive. Tells whether it opened.
    fn open_if_absent(&self, id: &str, open: impl FnOnce() -> T) -> bool {
        let mut alive = self.lock();
        if alive.contains_key(id) {
            return false;
        }
        alive.insert(id.to_owned(), open());
        true
    }

    /// Removes the connection from the registry and gives it to the caller, who closes it.
    fn take(&self, id: &str) -> Option<T> {
        self.lock().remove(id)
    }

    /// The identifiers of the live connections, in alphabetical order.
    #[cfg(test)]
    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.lock().keys().cloned().collect();
        ids.sort();
        ids
    }
}

pub struct AppState {
    pub db: Db,
    pub errors: ErrorLog,
    pub cookies: Arc<CookieStoreMutex>,
    pub http: reqwest::Client,
    pub session: Arc<TrSession>,
    pub prices: PriceBoard,
    pub market: Arc<Market>,
    /// The chart on screen, whose candles are kept up to date.
    pub displayed: watch::Sender<Option<Displayed>>,
    /// Instruments whose detailed sheet and news are being asked again.
    pub sheet_refreshing: Mutex<HashSet<String>>,
    pub news: Mutex<NewsRequests>,
    /// The client that talks to Anthropic with the API key.
    pub claude: Claude,
    /// Claude Code, for the requests made with the subscription.
    pub code: ClaudeCode,
    /// The requests to Claude in progress: feature, and instrument for an analysis.
    pub ai_running: Mutex<HashSet<(&'static str, Option<String>)>>,
    /// The conversation of the assistant, kept in memory only.
    pub conversation: tokio::sync::Mutex<Vec<serde_json::Value>>,
    emit: Emit,
    connections: Connections,
}

impl AppState {
    pub fn new(
        data_dir: &Path,
        on_errors_changed: impl Fn() + Send + Sync + 'static,
        emit: Emit,
    ) -> Result<Self, AppError> {
        let db = Db::open(&data_dir.join(DATABASE_FILE))?;
        let errors = ErrorLog::new(db.clone(), on_errors_changed);
        let cookies = Arc::new(CookieStoreMutex::default());
        let http = reqwest::Client::builder()
            .cookie_provider(Arc::clone(&cookies))
            .timeout(HTTP_TIMEOUT)
            .build()?;
        let session = Arc::new(TrSession::new(
            http.clone(),
            Arc::clone(&cookies),
            db.clone(),
            errors.clone(),
        ));
        let market = Arc::new(Market::new(db.clone(), errors.clone())?);
        let claude = Claude::new(errors.clone())?;
        let code = ClaudeCode::new(errors.clone(), &data_dir.join(CLAUDE_CODE_DIR));
        Ok(Self {
            db,
            errors,
            cookies,
            http,
            session,
            prices: PriceBoard::default(),
            market,
            displayed: watch::channel(None).0,
            sheet_refreshing: Mutex::default(),
            news: Mutex::default(),
            claude,
            code,
            ai_running: Mutex::default(),
            conversation: tokio::sync::Mutex::default(),
            emit,
            connections: Connections::default(),
        })
    }

    /// Judges the alerts of an instrument against what is already known of it.
    pub async fn check_alerts_now(&self, isin: &str) {
        if let Some(live) = self.prices.get(isin) {
            sync::check_alerts(&self.db, &self.errors, &self.emit, isin, live).await;
        }
        let (today, now) = alerts::today_and_now();
        self.tell_alerts(alerts::check_closes(&self.db, None, today, now).await)
            .await;
        self.tell_alerts(alerts::check_earnings(&self.db, isin, today, now).await)
            .await;
    }

    /// Tells of the alerts that triggered, or records why they could not be judged.
    pub async fn tell_alerts(&self, found: Result<Vec<alerts::Triggered>, AppError>) {
        sync::send_alerts(&self.errors, &self.emit, found).await;
    }

    /// The real time channel, when connected.
    pub fn channel(&self) -> Result<Channel, AppError> {
        self.connections
            .with(TRADE_REPUBLIC_CONNECTION, |live| live.channel.clone())
            .ok_or(AppError::NotConnected)
    }

    /// The price history channel, when connected.
    pub fn history_channel(&self) -> Result<Channel, AppError> {
        self.connections
            .with(TRADE_REPUBLIC_CONNECTION, |live| live.history.clone())
            .ok_or(AppError::NotConnected)
    }

    pub fn request_sync(&self, request: Request) {
        self.connections.with(TRADE_REPUBLIC_CONNECTION, |live| {
            // Fails only when the synchronisation has just been stopped.
            let _ = live.requests.send(request);
        });
    }

    /// Opens the main channel and synchronises once connected; stops both when the
    /// session is gone. Must be called from within the async runtime.
    pub fn follow_connection(&self, state: ConnectionState) {
        match state {
            ConnectionState::Connected => {
                self.connections
                    .open_if_absent(TRADE_REPUBLIC_CONNECTION, || self.go_live());
            }
            // The channel reconnects by itself.
            ConnectionState::Reconnecting => {}
            ConnectionState::LoggedOut
            | ConnectionState::WaitingConfirmation
            | ConnectionState::NeedsAuthenticatorCode => {
                if let Some(live) = self.connections.take(TRADE_REPUBLIC_CONNECTION) {
                    live.synchronisation.abort();
                    live.channel.close();
                    live.history.close();
                    self.prices.clear();
                }
            }
        }
    }

    fn go_live(&self) -> Live {
        let channel = Channel::open(Kind::Main, Arc::clone(&self.session), self.errors.clone());
        let history = Channel::open(
            Kind::History,
            Arc::clone(&self.session),
            self.errors.clone(),
        );
        let (requests, receiver) = mpsc::unbounded_channel();
        let context = Context {
            db: self.db.clone(),
            connection: catalogue::TRADE_REPUBLIC_CONNECTION.to_owned(),
            connector: Connector::TradeRepublic,
            errors: self.errors.clone(),
            session: Arc::clone(&self.session),
            channel: channel.clone(),
            prices: self.prices.clone(),
            market: Arc::clone(&self.market),
            emit: Arc::clone(&self.emit),
        };
        Live {
            channel,
            history: history.clone(),
            synchronisation: tokio::spawn(sync::run(context, history, receiver)),
            requests,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_opened_once_and_closed_by_the_one_who_takes_it() {
        let registry: Connections<u32> = Connections::default();
        assert_eq!(registry.with("tr", |n| *n), None);
        assert!(registry.open_if_absent("tr", || 1));
        // Connected again while alive: nothing is opened a second time.
        assert!(!registry.open_if_absent("tr", || unreachable!()));
        assert_eq!(registry.with("tr", |n| *n), Some(1));
        assert_eq!(registry.take("tr"), Some(1));
        assert_eq!(registry.take("tr"), None);
        assert!(registry.open_if_absent("tr", || 2));
    }

    #[test]
    fn connections_do_not_see_each_other() {
        let registry: Connections<&str> = Connections::default();
        registry.open_if_absent("b", || "second");
        registry.open_if_absent("a", || "first");
        assert_eq!(registry.ids(), ["a", "b"]);
        assert_eq!(registry.take("a"), Some("first"));
        assert_eq!(registry.with("b", |name| *name), Some("second"));
        assert_eq!(registry.ids(), ["b"]);
    }
}
