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
use crate::bourso::link::BoursoLink;
use crate::broker::catalogue::{BOURSOBANK_CONNECTION, IG_CONNECTION, TRADE_REPUBLIC_CONNECTION};
use crate::broker::{catalogue, Connector};
use crate::db::{connections, Db};
use crate::error::{AppError, ErrorLog};
use crate::ig::link::IgLink;
use crate::market::candles::Displayed;
use crate::market::Market;
use crate::sync::{self, Context, Emit, Event, NowGate, PriceBoard, Request};
use crate::tr::auth::TrSession;
use crate::tr::ws::{Channel, Kind};
use crate::views::connexions::SessionFacts;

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

/// What tells the screen that a connection changed when a broker's source writes a failure:
/// a failure of a data provider, such as Yahoo, says nothing of the connections.
fn broker_error_hook(emit: &Emit) -> impl Fn(&str) + Send + Sync + 'static {
    let emit = Arc::clone(emit);
    move |source| {
        if catalogue::is_broker_source(source) {
            emit(Event::ConnectionsChanged);
        }
    }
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
    /// Merges the requests to read again now.
    now: NowGate,
}

impl Live {
    /// Asks to read the positions and the operations again, unless that is already asked.
    fn sync_now(&self) {
        if self.now.ask() {
            // Fails only when the synchronisation has just been stopped.
            let _ = self.requests.send(Request::Now);
        }
    }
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
    fn ids_alive(&self) -> Vec<String> {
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
    /// Asks the prices of the public market to be read now.
    pub quotes: Arc<tokio::sync::Notify>,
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
    /// The connection the assistant speaks of and the conversation, kept in memory only.
    pub conversation: tokio::sync::Mutex<(Option<String>, Vec<serde_json::Value>)>,
    emit: Emit,
    connections: Connections,
    /// The connection of the leveraged broker: its session and its synchronisation (PLAN-9).
    pub ig: Arc<IgLink>,
    /// The connection of the bank (PLAN-19).
    pub bourso: Arc<BoursoLink>,
}

impl AppState {
    pub fn new(
        data_dir: &Path,
        on_errors_changed: impl Fn() + Send + Sync + 'static,
        emit: Emit,
    ) -> Result<Self, AppError> {
        let db = Db::open(&data_dir.join(DATABASE_FILE))?;
        let errors =
            ErrorLog::new(db.clone(), on_errors_changed).on_source(broker_error_hook(&emit));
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
        let ig = IgLink::new(
            db.clone(),
            errors.clone(),
            Arc::clone(&emit),
            Arc::new(crate::secrets::IgVault),
        )?;
        let bourso = BoursoLink::new(
            db.clone(),
            errors.clone(),
            Arc::clone(&emit),
            Arc::new(crate::secrets::BoursoVault),
        );
        Ok(Self {
            db,
            errors,
            cookies,
            http,
            session,
            prices: PriceBoard::default(),
            quotes: Arc::default(),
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
            ig,
            bourso,
        })
    }

    /// Judges the alerts of an instrument against what is already known of it.
    pub async fn check_alerts_now(&self, isin: &str) {
        if let Some(live) = self.prices.any(isin) {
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

    /// Asks the connection to read its positions and operations again. `NotConnected` when it
    /// is not alive; that is not a failure, and nothing is written to the journal.
    pub fn sync_now(&self, id: &str) -> Result<(), AppError> {
        if id == IG_CONNECTION {
            return if self.ig.sync_now() {
                Ok(())
            } else {
                Err(AppError::NotConnected)
            };
        }
        if id == BOURSOBANK_CONNECTION {
            return if self.bourso.sync_now() {
                Ok(())
            } else {
                Err(AppError::NotConnected)
            };
        }
        self.connections
            .with(id, Live::sync_now)
            .ok_or(AppError::NotConnected)
    }

    /// Opens the session of a connection again with what the vault holds, and reads everything
    /// again. The broker may ask for a confirmation on the phone. `NotConnected` when nothing is
    /// saved: the person must type the identifiers.
    pub fn reconnect(&self, id: &str) -> Result<(), AppError> {
        match id {
            IG_CONNECTION if self.ig.facts().credentials => {
                let ig = Arc::clone(&self.ig);
                tokio::spawn(async move { ig.resume().await });
                Ok(())
            }
            TRADE_REPUBLIC_CONNECTION => {
                let attempt = self
                    .session
                    .prepare_resume()
                    .ok_or(AppError::NotConnected)?;
                // Closed once the session is no longer connected, so that new channels open with it.
                self.close_live();
                let session = Arc::clone(&self.session);
                tokio::spawn(async move { session.resume(attempt).await });
                Ok(())
            }
            _ => Err(AppError::NotConnected),
        }
    }

    /// The same for every connection that is alive. `NotConnected` when there is none.
    pub fn sync_all_now(&self) -> Result<(), AppError> {
        let mut ids = self.connections.ids_alive();
        if self.ig.is_alive() {
            ids.push(IG_CONNECTION.to_owned());
        }
        if self.bourso.is_alive() {
            ids.push(BOURSOBANK_CONNECTION.to_owned());
        }
        if ids.is_empty() {
            return Err(AppError::NotConnected);
        }
        for id in ids {
            let _ = self.sync_now(&id);
        }
        Ok(())
    }

    /// What the sessions say, by connection (PLAN-8 D3). A connection without a session here has
    /// none to be connected through.
    pub fn sessions(&self) -> HashMap<String, SessionFacts> {
        HashMap::from([
            (
                TRADE_REPUBLIC_CONNECTION.to_owned(),
                SessionFacts {
                    state: self.session.status().state,
                    credentials: self.session.credentials_saved(),
                },
            ),
            (IG_CONNECTION.to_owned(), self.ig.facts()),
            (BOURSOBANK_CONNECTION.to_owned(), self.bourso.facts()),
        ])
    }

    /// Disconnects a connection and erases its identifiers. What it read stays, dated. Each
    /// broker erases its own secrets and no other's (PLAN-9 D11).
    pub async fn connection_logout(&self, id: &str) -> Result<(), AppError> {
        let wanted = id.to_owned();
        let broker = self
            .db
            .call(move |conn| {
                Ok(connections::list(conn)?
                    .into_iter()
                    .find(|row| row.id == wanted)
                    .map(|row| row.broker))
            })
            .await?
            .ok_or_else(|| AppError::Invalid(format!("Connexion inconnue : {id}")))?;
        match Connector::of_broker(&broker) {
            Some(Connector::TradeRepublic) => self.session.logout(),
            Some(Connector::Ig) => self.ig.logout(),
            Some(Connector::BoursoBank) => self.bourso.logout().await,
            // A file has no session and no secret.
            Some(Connector::Xtb | Connector::Linxea) => Ok(()),
            #[cfg(test)]
            Some(Connector::Fictif) => Ok(()),
            None => Err(AppError::Invalid(format!("Courtier inconnu : {broker}"))),
        }
    }

    /// Whether the real time source of the market answers (PLAN-8 D5). Today, that is the
    /// session of the connection `tr`.
    pub fn market_live(&self) -> bool {
        self.session.status().state == ConnectionState::Connected
    }

    /// The accounts of a connection changed without a synchronisation (a file was read, or what
    /// it gave was removed): every screen reads again.
    pub fn accounts_changed(&self) {
        self.quotes.notify_one();
        (self.emit)(Event::ConnectionsChanged);
        (self.emit)(Event::Done(crate::sync::Done::Transactions));
    }

    pub fn request_sync(&self, request: Request) {
        if matches!(request, Request::WatchlistChanged | Request::AlertsChanged) {
            self.quotes.notify_one();
        }
        self.connections.with(TRADE_REPUBLIC_CONNECTION, |live| {
            // Fails only when the synchronisation has just been stopped.
            let _ = live.requests.send(request);
        });
    }

    /// What the loop of the prices of the public market works with.
    pub fn market_quotes(&self) -> sync::quotes::Quotes {
        sync::quotes::Quotes {
            db: self.db.clone(),
            errors: self.errors.clone(),
            market: Arc::clone(&self.market),
            prices: self.prices.clone(),
            emit: Arc::clone(&self.emit),
            wake: Arc::clone(&self.quotes),
        }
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
            | ConnectionState::NeedsAuthenticatorCode => self.close_live(),
        }
    }

    fn close_live(&self) {
        if let Some(live) = self.connections.take(TRADE_REPUBLIC_CONNECTION) {
            live.synchronisation.abort();
            live.channel.close();
            live.history.close();
            self.prices.clear();
        }
    }

    fn go_live(&self) -> Live {
        let now = NowGate::default();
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
            synchronisation: tokio::spawn(sync::run(context, history, receiver, now.clone())),
            requests,
            now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many times the screen is told a connection changed, and the log that tells it.
    fn counted() -> (Arc<std::sync::atomic::AtomicUsize>, Emit) {
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let for_emit = Arc::clone(&count);
        let emit: Emit = Arc::new(move |event| {
            if matches!(event, Event::ConnectionsChanged) {
                for_emit.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
        (count, emit)
    }

    #[tokio::test]
    async fn a_failure_of_a_broker_changes_the_connections_but_not_one_of_yahoo() {
        let (count, emit) = counted();
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db, || {}).on_source(broker_error_hook(&emit));
        let told = || count.load(std::sync::atomic::Ordering::Relaxed);
        log.record_error("YAHOO", "chart", "pas de réponse").await;
        log.record_error("ANTHROPIC", "messages", "refusé").await;
        log.record_error("INCONNU", "x", "écrit sous APP").await;
        assert_eq!(told(), 0);
        log.record_error("TRADE_REPUBLIC", "export", "pas de réponse")
            .await;
        assert_eq!(told(), 1);
    }

    #[tokio::test]
    async fn asking_to_read_a_connection_that_is_not_alive_writes_nothing_to_the_journal() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let folder = std::env::temp_dir().join(format!("vigie-etat-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (_, emit) = counted();
        let state = AppState::new(&folder, || {}, emit).unwrap();
        assert!(matches!(state.sync_now("tr"), Err(AppError::NotConnected)));
        assert!(matches!(state.sync_all_now(), Err(AppError::NotConnected)));
        // Without identifiers there is nothing to connect again with: the form must ask.
        assert!(matches!(state.reconnect("ig"), Err(AppError::NotConnected)));
        assert!(matches!(
            state.reconnect("xtb"),
            Err(AppError::NotConnected)
        ));
        let rows = state
            .db
            .call(|conn| crate::db::repo::app_errors_recent(conn, 10))
            .await
            .unwrap();
        assert!(rows.is_empty());
        assert!(!state.market_live());
        drop(state);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn logging_out_a_connection_that_does_not_exist_is_refused() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let folder = std::env::temp_dir().join(format!("vigie-deconnexion-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (_, emit) = counted();
        let state = AppState::new(&folder, || {}, emit).unwrap();
        // Neither the vault of Trade Republic nor the one of IG is reached for a name unknown.
        let refused = state.connection_logout("inconnue").await;
        assert!(matches!(refused, Err(AppError::Invalid(_))), "{refused:?}");
        // IG is not connected, and the state says so, without any card for it.
        let sessions = state.sessions();
        assert_eq!(sessions["ig"].state, ConnectionState::LoggedOut);
        assert!(!sessions["ig"].credentials);
        assert!(matches!(state.sync_now("ig"), Err(AppError::NotConnected)));
        drop(state);
        let _ = std::fs::remove_dir_all(&folder);
    }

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
        assert_eq!(registry.ids_alive(), ["a", "b"]);
        assert_eq!(registry.take("a"), Some("first"));
        assert_eq!(registry.with("b", |name| *name), Some("second"));
        assert_eq!(registry.ids_alive(), ["b"]);
    }
}
