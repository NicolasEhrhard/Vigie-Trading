//! The connection of IG as the application holds it (PLAN-9, lot 99): the identifiers kept in the
//! vault, the session that is open, and the synchronisation that runs while it is.
//!
//! Nothing here talks to IG but through `IgClient`, and nothing writes a secret but the `Vault`
//! it is given: the tests give it a vault in memory, the application the Credential Manager.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::{base_url, http_client, Credentials, Environment, IgClient, Settings};
use crate::broker::catalogue::{IG, IG_CONNECTION};
use crate::db::{connections, leverage, Db};
use crate::error::{AppError, ErrorLog};
use crate::state::ConnectionState;
use crate::sync::leverage::{self as reading, Link, Reading};
use crate::sync::{Emit, Event, NowGate};
use crate::views::connexions::SessionFacts;

/// The name of the connection in the list (D8 of PLAN-8: one per broker).
const LABEL: &str = "IG";
/// A login that failed for lack of a network is tried again after this long.
const RETRY_IN: Duration = Duration::from_secs(60);

/// Where the identifiers are kept (PLAN-9 D3).
pub trait Vault: Send + Sync {
    fn save(&self, credentials: &Credentials, environment: Environment) -> Result<(), AppError>;
    fn load(&self) -> Result<Option<(Credentials, Environment)>, AppError>;
    /// Erases every secret of the connection, and no other.
    fn clear(&self) -> Result<(), AppError>;
}

/// What runs while the connection is connected.
struct Running {
    task: JoinHandle<()>,
    /// The client of the session, for what a screen asks to read (the candles).
    client: Arc<IgClient>,
    requests: mpsc::UnboundedSender<()>,
    now: NowGate,
}

/// The sentence the form shows for a login that failed.
fn login_message(error: &AppError) -> String {
    match error {
        AppError::Market { message, .. } => message.clone(),
        AppError::Http(_) => "Impossible de joindre IG. Vérifie ta connexion à Internet.".into(),
        other => other.to_string(),
    }
}

pub struct IgLink {
    db: Db,
    errors: ErrorLog,
    emit: Emit,
    vault: Arc<dyn Vault>,
    http: reqwest::Client,
    base: Box<dyn Fn(Environment) -> String + Send + Sync>,
    settings: Settings,
    retry_in: Duration,
    state: Arc<Mutex<ConnectionState>>,
    credentials_saved: AtomicBool,
    running: Mutex<Option<Running>>,
    reading_candles: Mutex<HashSet<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl IgLink {
    pub fn new(
        db: Db,
        errors: ErrorLog,
        emit: Emit,
        vault: Arc<dyn Vault>,
    ) -> Result<Arc<Self>, AppError> {
        Ok(Self::with(
            db,
            errors,
            emit,
            vault,
            http_client()?,
            Box::new(base_url),
            Settings::default(),
            RETRY_IN,
        ))
    }

    /// With everything chosen: what the tests use.
    #[allow(clippy::too_many_arguments)]
    pub fn with(
        db: Db,
        errors: ErrorLog,
        emit: Emit,
        vault: Arc<dyn Vault>,
        http: reqwest::Client,
        base: Box<dyn Fn(Environment) -> String + Send + Sync>,
        settings: Settings,
        retry_in: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            errors,
            emit,
            vault,
            http,
            base,
            settings,
            retry_in,
            state: Arc::new(Mutex::new(ConnectionState::LoggedOut)),
            credentials_saved: AtomicBool::new(false),
            running: Mutex::new(None),
            reading_candles: Mutex::new(HashSet::new()),
        })
    }

    /// What the connection says of its session, for its state on the screen.
    pub fn facts(&self) -> SessionFacts {
        SessionFacts {
            state: *lock(&self.state),
            credentials: self.credentials_saved.load(Ordering::Relaxed),
        }
    }

    /// Whether a synchronisation runs.
    pub fn is_alive(&self) -> bool {
        lock(&self.running).is_some()
    }

    /// The client of the session while it is open; nothing is asked of IG otherwise.
    pub fn client(&self) -> Option<Arc<IgClient>> {
        if *lock(&self.state) != ConnectionState::Connected {
            return None;
        }
        lock(&self.running)
            .as_ref()
            .map(|running| Arc::clone(&running.client))
    }

    /// Books the read of one series of candles: `false` when it is already being read.
    pub fn begin_candles(&self, series: &str) -> bool {
        lock(&self.reading_candles).insert(series.to_owned())
    }

    pub fn end_candles(&self, series: &str) {
        lock(&self.reading_candles).remove(series);
    }

    /// Asks to read again now, unless that is already asked. `false` when nothing runs.
    pub fn sync_now(&self) -> bool {
        match lock(&self.running).as_ref() {
            Some(running) => {
                if running.now.ask() {
                    // Fails only when the synchronisation has just been stopped.
                    let _ = running.requests.send(());
                }
                true
            }
            None => false,
        }
    }

    /// Logs in with what the person typed. The identifiers are kept only once IG accepted them.
    /// The error is a sentence for the form.
    pub async fn login(
        self: &Arc<Self>,
        credentials: Credentials,
        environment: Environment,
    ) -> Result<(), String> {
        let credentials = Credentials {
            api_key: credentials.api_key.trim().to_owned(),
            identifier: credentials.identifier.trim().to_owned(),
            password: credentials.password,
            account: credentials
                .account
                .map(|account| account.trim().to_owned())
                .filter(|account| !account.is_empty()),
        };
        if credentials.account.as_ref().is_some_and(|account| {
            !account.chars().all(|letter| letter.is_ascii_alphanumeric()) || account.len() > 20
        }) {
            return Err("Le numéro de compte ne contient que des lettres et des chiffres.".into());
        }
        if credentials.api_key.is_empty()
            || credentials.identifier.is_empty()
            || credentials.password.is_empty()
        {
            return Err("Remplis la clé d'API, l'identifiant et le mot de passe.".into());
        }
        let client = Arc::new(IgClient::with_settings(
            self.http.clone(),
            &(self.base)(environment),
            credentials.clone(),
            self.settings,
        ));
        if let Err(error) = client.login().await {
            // Written in the journal like any failure of IG, so that the card can say it; the
            // form says it too.
            self.errors
                .record_error(super::SOURCE, "login", &error.to_string())
                .await;
            (self.emit)(Event::ConnectionsChanged);
            return Err(login_message(&error));
        }
        self.vault
            .save(&credentials, environment)
            .map_err(|error| format!("Vigie n'a pas pu enregistrer tes identifiants : {error}"))?;
        self.credentials_saved.store(true, Ordering::Relaxed);
        let now = chrono::Utc::now().timestamp();
        self.db
            .call(move |conn| {
                let changed = connections::ensure(
                    conn,
                    IG_CONNECTION,
                    IG,
                    LABEL,
                    environment.as_column(),
                    now,
                )?;
                if changed {
                    leverage::forget_connection(conn, IG_CONNECTION)?;
                }
                Ok(())
            })
            .await
            .map_err(|error| error.to_string())?;
        self.start(client, true);
        Ok(())
    }

    /// At the start of the application: connects again with what the vault holds, if it holds
    /// something. Never asks the person anything.
    pub async fn resume(self: &Arc<Self>) {
        match self.vault.load() {
            Ok(Some((credentials, environment))) => {
                self.credentials_saved.store(true, Ordering::Relaxed);
                let client = Arc::new(IgClient::with_settings(
                    self.http.clone(),
                    &(self.base)(environment),
                    credentials,
                    self.settings,
                ));
                self.start(client, false);
            }
            Ok(None) => {}
            Err(error) => {
                self.errors
                    .record_error("APP", "vault", &error.to_string())
                    .await;
            }
        }
    }

    /// Stops the synchronisation and erases the identifiers. What was read stays, dated.
    pub fn logout(&self) -> Result<(), AppError> {
        if let Some(running) = lock(&self.running).take() {
            running.task.abort();
        }
        *lock(&self.state) = ConnectionState::LoggedOut;
        let cleared = self.vault.clear();
        self.credentials_saved.store(false, Ordering::Relaxed);
        (self.emit)(Event::ConnectionsChanged);
        cleared
    }

    /// Starts the synchronisation, in place of the one that runs.
    fn start(self: &Arc<Self>, client: Arc<IgClient>, logged_in: bool) {
        let (requests, receiver) = mpsc::unbounded_channel();
        let now = NowGate::default();
        let state = Arc::clone(&self.state);
        let emit = Arc::clone(&self.emit);
        let report = move |link: Link| {
            let next = match link {
                Link::Connecting => ConnectionState::Reconnecting,
                Link::Connected => ConnectionState::Connected,
                Link::Refused => ConnectionState::LoggedOut,
            };
            let changed = std::mem::replace(&mut *lock(&state), next) != next;
            if changed {
                emit(Event::ConnectionsChanged);
            }
        };
        let asking = Arc::clone(&client);
        let source = Reading {
            db: self.db.clone(),
            connection: IG_CONNECTION.to_owned(),
            errors: self.errors.clone(),
            emit: Arc::clone(&self.emit),
        };
        let retry_in = self.retry_in;
        let task = tokio::spawn(reading::run(
            source,
            client,
            receiver,
            now.clone(),
            report,
            logged_in,
            reading::Pace {
                login_retry_in: retry_in,
                ..reading::Pace::default()
            },
        ));
        let mut running = lock(&self.running);
        if let Some(old) = running.replace(Running {
            task,
            client: asking,
            requests,
            now,
        }) {
            old.task.abort();
        }
        if logged_in {
            *lock(&self.state) = ConnectionState::Connected;
        } else {
            *lock(&self.state) = ConnectionState::Reconnecting;
        }
        (self.emit)(Event::ConnectionsChanged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo;
    use crate::ig::faux_serveur::{FauxServeur, Reply};
    use std::sync::atomic::AtomicUsize;

    const KEY: &str = "CLE-FICTIVE";
    const IDENTIFIER: &str = "identifiant-fictif";
    const PASSWORD: &str = "mot-de-passe-fictif";

    /// A vault in memory: the tests never touch the real one.
    #[derive(Default)]
    struct MemoryVault {
        kept: Mutex<Option<(Credentials, Environment)>>,
        saved: AtomicUsize,
        cleared: AtomicUsize,
    }

    impl Vault for MemoryVault {
        fn save(
            &self,
            credentials: &Credentials,
            environment: Environment,
        ) -> Result<(), AppError> {
            *lock(&self.kept) = Some((credentials.clone(), environment));
            self.saved.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }

        fn load(&self) -> Result<Option<(Credentials, Environment)>, AppError> {
            Ok(lock(&self.kept).clone())
        }

        fn clear(&self) -> Result<(), AppError> {
            *lock(&self.kept) = None;
            self.cleared.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    fn credentials() -> Credentials {
        Credentials {
            api_key: KEY.into(),
            identifier: IDENTIFIER.into(),
            password: PASSWORD.into(),
            account: None,
        }
    }

    struct Bench {
        link: Arc<IgLink>,
        vault: Arc<MemoryVault>,
        db: Db,
        server: FauxServeur,
        told: Arc<AtomicUsize>,
    }

    async fn bench() -> Bench {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let server = FauxServeur::standard().await;
        let db = Db::open_in_memory().unwrap();
        let vault = Arc::new(MemoryVault::default());
        let told = Arc::new(AtomicUsize::new(0));
        let for_emit = Arc::clone(&told);
        let emit: Emit = Arc::new(move |event| {
            if matches!(event, Event::ConnectionsChanged) {
                for_emit.fetch_add(1, Ordering::Relaxed);
            }
        });
        let url = server.url.clone();
        let link = IgLink::with(
            db.clone(),
            ErrorLog::new(db.clone(), || {}),
            emit,
            vault.clone(),
            reqwest::Client::builder().no_proxy().build().unwrap(),
            Box::new(move |_| url.clone()),
            Settings {
                calls_per_minute: 1000,
                quota_wait: Duration::from_millis(1),
            },
            Duration::from_millis(20),
        );
        Bench {
            link,
            vault,
            db,
            server,
            told,
        }
    }

    /// Waits for the first read to be stamped.
    async fn read_done(db: &Db) {
        for _ in 0..200 {
            let rows = db.call(|conn| connections::list(conn)).await.unwrap();
            if rows
                .iter()
                .any(|row| row.id == IG_CONNECTION && row.last_sync_at.is_some())
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the first read never ended");
    }

    async fn journal(db: &Db) -> Vec<(String, String, String)> {
        db.call(|conn| repo::app_errors_recent(conn, 50))
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.source, row.topic, row.message))
            .collect()
    }

    #[tokio::test]
    async fn logging_in_keeps_the_identifiers_creates_the_connection_and_reads_it() {
        let bench = bench().await;
        assert_eq!(bench.link.facts().state, ConnectionState::LoggedOut);
        assert!(!bench.link.facts().credentials);

        bench
            .link
            .login(credentials(), Environment::Demo)
            .await
            .unwrap();
        let facts = bench.link.facts();
        assert_eq!(facts.state, ConnectionState::Connected);
        assert!(facts.credentials);
        let (kept, environment) = bench.vault.load().unwrap().unwrap();
        assert_eq!(
            (
                kept.api_key.as_str(),
                kept.identifier.as_str(),
                kept.password.as_str()
            ),
            (KEY, IDENTIFIER, PASSWORD)
        );
        assert_eq!(environment, Environment::Demo);

        read_done(&bench.db).await;
        let rows = bench.db.call(|conn| connections::list(conn)).await.unwrap();
        let ig = rows.iter().find(|row| row.id == IG_CONNECTION).unwrap();
        assert_eq!(
            (ig.broker.as_str(), ig.environment.as_str()),
            ("IG", "DEMO")
        );
        let accounts = bench
            .db
            .call(|conn| leverage::accounts_of(conn, IG_CONNECTION))
            .await
            .unwrap();
        assert_eq!(accounts.len(), 2);
        assert!(bench.told.load(Ordering::Relaxed) > 0);
        // One login, not two: the session the form opened is the one the reading uses.
        let logins = bench
            .server
            .seen()
            .iter()
            .filter(|seen| seen.method == "POST" && seen.path == "/session")
            .count();
        assert_eq!(logins, 1);
        // The journal is empty and, whatever it held, would hold no identifier.
        assert!(journal(&bench.db).await.is_empty());
    }

    #[tokio::test]
    async fn a_refusal_keeps_nothing_and_leaks_nothing() {
        let bench = bench().await;
        bench.server.route(
            "POST",
            "/session",
            vec![Reply::json(
                401,
                r#"{"errorCode":"error.security.invalid-details"}"#,
            )],
        );
        let message = bench
            .link
            .login(credentials(), Environment::Demo)
            .await
            .unwrap_err();
        assert!(message.contains("refuse"), "{message}");
        for secret in [KEY, IDENTIFIER, PASSWORD] {
            assert!(!message.contains(secret));
        }
        assert_eq!(bench.vault.saved.load(Ordering::Relaxed), 0);
        assert!(bench.vault.load().unwrap().is_none());
        assert!(!bench.link.is_alive());
        let facts = bench.link.facts();
        assert_eq!(facts.state, ConnectionState::LoggedOut);
        assert!(!facts.credentials);
        // No connection was created, so the card does not appear.
        let rows = bench.db.call(|conn| connections::list(conn)).await.unwrap();
        assert!(rows.iter().all(|row| row.id != IG_CONNECTION));
        let failures = journal(&bench.db).await;
        assert_eq!(failures.len(), 1);
        assert_eq!(
            (failures[0].0.as_str(), failures[0].1.as_str()),
            ("IG", "login")
        );
        for (_, _, text) in &failures {
            for secret in [KEY, IDENTIFIER, PASSWORD] {
                assert!(!text.contains(secret), "{text}");
            }
        }
    }

    #[tokio::test]
    async fn an_empty_field_is_told_before_anything_is_sent() {
        let bench = bench().await;
        let mut missing = credentials();
        missing.password.clear();
        let message = bench
            .link
            .login(missing, Environment::Live)
            .await
            .unwrap_err();
        assert!(message.starts_with("Remplis"), "{message}");
        assert!(bench.server.seen().is_empty());
    }

    #[tokio::test]
    async fn logging_out_erases_the_identifiers_and_keeps_what_was_read() {
        let bench = bench().await;
        bench
            .link
            .login(credentials(), Environment::Demo)
            .await
            .unwrap();
        read_done(&bench.db).await;
        bench.link.logout().unwrap();
        assert!(bench.vault.load().unwrap().is_none());
        assert_eq!(bench.vault.cleared.load(Ordering::Relaxed), 1);
        let facts = bench.link.facts();
        assert_eq!(facts.state, ConnectionState::LoggedOut);
        assert!(!facts.credentials);
        assert!(!bench.link.is_alive());
        assert!(!bench.link.sync_now());
        // What was read is still there, dated: the card says « Déconnecté ».
        let accounts = bench
            .db
            .call(|conn| leverage::accounts_of(conn, IG_CONNECTION))
            .await
            .unwrap();
        assert_eq!(accounts.len(), 2);
        let rows = bench.db.call(|conn| connections::list(conn)).await.unwrap();
        assert!(rows
            .iter()
            .find(|row| row.id == IG_CONNECTION)
            .unwrap()
            .last_sync_at
            .is_some());
    }

    #[tokio::test]
    async fn the_application_connects_again_by_itself_with_the_vault() {
        let bench = bench().await;
        bench.vault.save(&credentials(), Environment::Live).unwrap();
        // The connection exists since the first time it was made.
        bench
            .db
            .call(|conn| connections::ensure(conn, IG_CONNECTION, "IG", "IG", "LIVE", 1))
            .await
            .unwrap();
        bench.link.resume().await;
        assert!(bench.link.facts().credentials);
        read_done(&bench.db).await;
        assert_eq!(bench.link.facts().state, ConnectionState::Connected);
        assert!(bench.link.is_alive());
        // Asking to read again now is possible while it runs.
        assert!(bench.link.sync_now());
    }

    #[tokio::test]
    async fn an_empty_vault_connects_nothing() {
        let bench = bench().await;
        bench.link.resume().await;
        assert!(!bench.link.is_alive());
        assert!(bench.server.seen().is_empty());
        assert_eq!(bench.link.facts().state, ConnectionState::LoggedOut);
    }

    #[tokio::test]
    async fn a_refusal_while_resuming_stops_without_insisting() {
        let bench = bench().await;
        bench.vault.save(&credentials(), Environment::Live).unwrap();
        bench.server.route(
            "POST",
            "/session",
            vec![Reply::json(
                401,
                r#"{"errorCode":"error.security.invalid-details"}"#,
            )],
        );
        bench.link.resume().await;
        for _ in 0..200 {
            if !journal(&bench.db).await.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let logins = bench
            .server
            .seen()
            .iter()
            .filter(|seen| seen.path == "/session")
            .count();
        // One attempt: a wrong password tried again would only lock the account.
        assert_eq!(logins, 1);
        let facts = bench.link.facts();
        assert_eq!(facts.state, ConnectionState::LoggedOut);
        // The identifiers stay, so that the card offers « Se connecter ».
        assert!(facts.credentials);
    }

    #[tokio::test]
    async fn without_a_network_it_waits_and_connects_by_itself_when_it_comes_back() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        // An address where nobody listens yet.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = free.local_addr().unwrap().to_string();
        drop(free);
        let url = format!("http://{address}");
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::ensure(conn, IG_CONNECTION, "IG", "IG", "DEMO", 1))
            .await
            .unwrap();
        let vault = Arc::new(MemoryVault::default());
        vault.save(&credentials(), Environment::Demo).unwrap();
        let link = IgLink::with(
            db.clone(),
            ErrorLog::new(db.clone(), || {}),
            Arc::new(|_| {}),
            vault.clone(),
            reqwest::Client::builder().no_proxy().build().unwrap(),
            Box::new(move |_| url.clone()),
            Settings {
                calls_per_minute: 1000,
                quota_wait: Duration::from_millis(1),
            },
            Duration::from_millis(20),
        );
        link.resume().await;
        for _ in 0..200 {
            if !journal(&db).await.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Not a refusal: the identifiers are not given up on, the connection is « Reconnexion ».
        assert_eq!(link.facts().state, ConnectionState::Reconnecting);
        let failures = journal(&db).await;
        assert!(failures
            .iter()
            .all(|(source, topic, _)| source == "IG" && topic == "login"));
        assert!(link.is_alive());
        // The network is back.
        let _server = FauxServeur::standard_at(&address).await;
        read_done(&db).await;
        assert_eq!(link.facts().state, ConnectionState::Connected);
        assert_eq!(vault.cleared.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn another_environment_does_not_inherit_the_accounts_of_the_first() {
        let bench = bench().await;
        bench
            .link
            .login(credentials(), Environment::Demo)
            .await
            .unwrap();
        read_done(&bench.db).await;
        // The real account has only one account at IG.
        bench.server.route(
            "GET",
            "/accounts",
            vec![Reply::json(
                200,
                r#"{"accounts":[{"accountId":"RRRRR","accountName":"Réel","accountType":"CFD","balance":{"balance":5,"deposit":0,"profitLoss":0,"available":5},"currency":"EUR"}]}"#,
            )],
        );
        bench
            .link
            .login(credentials(), Environment::Live)
            .await
            .unwrap();
        for _ in 0..200 {
            let accounts = bench
                .db
                .call(|conn| leverage::accounts_of(conn, IG_CONNECTION))
                .await
                .unwrap();
            if accounts.iter().any(|a| a.external_id == "RRRRR") {
                assert_eq!(accounts.len(), 1, "{accounts:?}");
                let rows = bench.db.call(|conn| connections::list(conn)).await.unwrap();
                let ig = rows.iter().find(|row| row.id == IG_CONNECTION).unwrap();
                assert_eq!(ig.environment, "LIVE");
                assert_eq!(bench.vault.load().unwrap().unwrap().1, Environment::Live);
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the real account was never read");
    }

    #[test]
    fn a_trial_server_is_followed_only_for_a_copy_of_the_data_and_only_on_this_machine() {
        use crate::ig::trial_url;
        let local = Some("http://127.0.0.1:5555");
        assert_eq!(trial_url(true, local), Some("http://127.0.0.1:5555".into()));
        assert_eq!(
            trial_url(true, Some("http://localhost:9/x")),
            Some("http://localhost:9/x".into())
        );
        // The real data never follow it.
        assert_eq!(trial_url(false, local), None);
        // Nor does an address that is not this machine's, even for a copy.
        for elsewhere in [
            "https://api.ig.com/gateway/deal",
            "http://127.0.0.1.example.com",
            "http://localhost.example.com",
            "ftp://127.0.0.1",
            "",
        ] {
            assert_eq!(trial_url(true, Some(elsewhere)), None, "{elsewhere}");
        }
        assert_eq!(trial_url(true, None), None);
    }
}
