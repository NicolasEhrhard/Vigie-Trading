//! Web login "v2" (confirmed on the phone), session upkeep and resume at startup.
//!
//! Nothing here may write the phone number, the PIN or a cookie anywhere but in the
//! Windows Credential Manager.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::{Method, RequestBuilder};
use reqwest_cookie_store::CookieStoreMutex;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};
use tokio::time::{sleep, Instant};

use crate::db::Db;
use crate::error::{AppError, ErrorLog};
use crate::secrets::{self, Credentials};
use crate::state::ConnectionState;
use crate::tr::{device, topics, Profile, HOST, SESSION_REFRESH_SECS};

const SOURCE: &str = "TRADE_REPUBLIC";
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const CODE_CHECK_INTERVAL: Duration = Duration::from_millis(500);
const DEFAULT_LOGIN_WINDOW: Duration = Duration::from_secs(120);
const RETRY_DELAYS_SECS: [u64; 5] = [1, 2, 5, 10, 30];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub state: ConnectionState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds_left: Option<u64>,
}

/// Why a login or web call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// The request never reached the server.
    Unreachable,
    Network,
    Refused {
        status: u16,
        code: Option<String>,
    },
    /// The login process ended with a status other than success.
    ProcessFailed(String),
    InvalidResponse,
    Timeout,
    Cancelled,
    /// Database or credential store failure.
    Local,
}

impl CallError {
    /// Code understood by the screen.
    pub fn code(&self) -> String {
        match self {
            Self::Unreachable | Self::Network => "NETWORK".into(),
            Self::Refused {
                code: Some(code), ..
            } => code.clone(),
            Self::Refused { status, .. } => format!("HTTP_{status}"),
            Self::ProcessFailed(status) => status.clone(),
            Self::InvalidResponse => "INVALID_RESPONSE".into(),
            Self::Timeout => "TIMEOUT".into(),
            Self::Cancelled => "CANCELLED".into(),
            Self::Local => "LOCAL".into(),
        }
    }

    /// Worth retrying later with the same cookies.
    fn is_temporary(&self) -> bool {
        match self {
            Self::Unreachable | Self::Network => true,
            Self::Refused { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }

    fn is_session_refused(&self) -> bool {
        matches!(
            self,
            Self::Refused {
                status: 401 | 403,
                ..
            }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    LoggedOut,
    Resuming,
    NeedsCode,
    WaitingConfirmation,
    Authenticated,
}

#[derive(Debug)]
struct Inner {
    phase: Phase,
    /// Whether the main real time connection is up.
    link_up: bool,
    /// Changes on every new login, resume or logout, which cancels the previous one.
    attempt: u64,
    deadline: Option<Instant>,
    process_id: Option<String>,
    last_refresh: Option<Instant>,
    securities_account: Option<String>,
}

/// The state a trial forces (PLAN-8 D10), from `VIGIE_ESSAI_ETAT`. Only with `VIGIE_DATA_DIR`,
/// that is on a copy of the data: the published version never reads it, and nothing is sent.
#[cfg(any(debug_assertions, test))]
fn trial_state(copy_of_the_data: bool, wanted: Option<&str>) -> Option<ConnectionState> {
    if !copy_of_the_data {
        return None;
    }
    match wanted? {
        "code" => Some(ConnectionState::NeedsAuthenticatorCode),
        "attente" => Some(ConnectionState::WaitingConfirmation),
        "reconnexion" => Some(ConnectionState::Reconnecting),
        _ => None,
    }
}

#[cfg(debug_assertions)]
fn forced_state() -> Option<ConnectionState> {
    let wanted = std::env::var("VIGIE_ESSAI_ETAT").ok();
    trial_state(
        std::env::var_os("VIGIE_DATA_DIR").is_some(),
        wanted.as_deref(),
    )
}

#[cfg(not(debug_assertions))]
fn forced_state() -> Option<ConnectionState> {
    None
}

impl Inner {
    fn status(&self) -> AuthStatus {
        let state = match self.phase {
            Phase::LoggedOut => ConnectionState::LoggedOut,
            Phase::Resuming => ConnectionState::Reconnecting,
            Phase::NeedsCode => ConnectionState::NeedsAuthenticatorCode,
            Phase::WaitingConfirmation => ConnectionState::WaitingConfirmation,
            Phase::Authenticated if self.link_up => ConnectionState::Connected,
            Phase::Authenticated => ConnectionState::Reconnecting,
        };
        let state = forced_state().unwrap_or(state);
        let seconds_left = self
            .deadline
            .map(|deadline| deadline.saturating_duration_since(Instant::now()).as_secs());
        AuthStatus {
            state,
            seconds_left,
        }
    }
}

pub struct TrSession {
    http: reqwest::Client,
    cookies: Arc<CookieStoreMutex>,
    db: Db,
    errors: ErrorLog,
    inner: Mutex<Inner>,
    status: watch::Sender<AuthStatus>,
    /// Whether secrets of the connection are saved: read once at the start, then followed at
    /// each login and logout, never read again (PLAN-8 D6).
    credentials_saved: AtomicBool,
    refresh_lock: tokio::sync::Mutex<()>,
    refused: Notify,
}

impl TrSession {
    /// `http` must use `cookies` as its cookie store.
    pub fn new(
        http: reqwest::Client,
        cookies: Arc<CookieStoreMutex>,
        db: Db,
        errors: ErrorLog,
    ) -> Self {
        let inner = Inner {
            phase: Phase::LoggedOut,
            link_up: true,
            attempt: 0,
            deadline: None,
            process_id: None,
            last_refresh: None,
            securities_account: None,
        };
        let (status, _) = watch::channel(inner.status());
        Self {
            http,
            cookies,
            db,
            errors,
            inner: Mutex::new(inner),
            status,
            credentials_saved: AtomicBool::new(false),
            refresh_lock: tokio::sync::Mutex::new(()),
            refused: Notify::new(),
        }
    }

    pub fn status(&self) -> AuthStatus {
        self.inner().status()
    }

    pub fn subscribe_status(&self) -> watch::Receiver<AuthStatus> {
        self.status.subscribe()
    }

    /// Whether identifiers or a session are saved in the vault.
    pub fn credentials_saved(&self) -> bool {
        self.credentials_saved.load(Ordering::Relaxed)
    }

    pub fn is_authenticated(&self) -> bool {
        self.inner().phase == Phase::Authenticated
    }

    pub fn securities_account(&self) -> Option<String> {
        self.inner().securities_account.clone()
    }

    pub fn set_link_up(&self, link_up: bool) {
        self.update(|inner| inner.link_up = link_up);
    }

    pub async fn profile(&self) -> Result<Profile, AppError> {
        Profile::load(&self.db).await
    }

    /// `Cookie` header of the real time channel.
    pub fn cookie_header(&self) -> String {
        let store = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .iter_unexpired()
            .filter(|cookie| String::from(&cookie.domain).ends_with("traderepublic.com"))
            .map(|cookie| format!("{}={}", cookie.name(), cookie.value()))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Interactive login. The error is the code shown by the screen.
    pub async fn login(&self, phone: &str, pin: &str) -> Result<(), String> {
        let attempt = self.begin(Phase::LoggedOut);
        let credentials = Credentials {
            phone: phone.to_owned(),
            pin: pin.to_owned(),
        };
        match self.run_login(attempt, &credentials).await {
            Ok(()) => Ok(()),
            Err(error) => {
                // Ignored when a newer attempt has taken over.
                let _ = self.advance(attempt, abandon);
                Err(error.code())
            }
        }
    }

    pub async fn submit_code(&self, code: &str) -> Result<(), String> {
        let (attempt, process_id) = {
            let inner = self.inner();
            match (&inner.phase, &inner.process_id) {
                (Phase::NeedsCode, Some(process_id)) => (inner.attempt, process_id.clone()),
                _ => return Err("NO_PENDING_LOGIN".into()),
            }
        };
        let path = format!("{}/authenticator-verification", process_path(&process_id));
        let request = self
            .login_request(Method::POST, &path)
            .await
            .map_err(|error| error.code())?
            .json(&json!({ "code": code }));
        self.send("authenticator-verification", request, &[code, &process_id])
            .await
            .map_err(|error| error.code())?;
        self.advance(attempt, |inner| inner.phase = Phase::WaitingConfirmation)
            .map_err(|error| error.code())
    }

    /// Disconnects and forgets the credentials.
    pub fn logout(&self) -> Result<(), AppError> {
        // Before the status changes, which makes the screen read this again.
        self.credentials_saved.store(false, Ordering::Relaxed);
        self.begin(Phase::LoggedOut);
        self.update(|inner| inner.securities_account = None);
        self.clear_cookie_jar();
        secrets::clear_all().inspect_err(|_| self.credentials_saved.store(true, Ordering::Relaxed))
    }

    /// Returns the attempt to give to `resume` when something was saved by a previous run.
    pub fn prepare_resume(&self) -> Option<u64> {
        let saved = matches!(secrets::load_cookies(), Ok(Some(_)))
            || matches!(secrets::load_credentials(), Ok(Some(_)));
        self.credentials_saved.store(saved, Ordering::Relaxed);
        saved.then(|| self.begin(Phase::Resuming))
    }

    /// Reuses the saved cookies, else logs in again with the saved credentials.
    pub async fn resume(&self, attempt: u64) {
        match secrets::load_cookies() {
            Ok(Some(store)) => {
                *self.cookies.lock().unwrap_or_else(PoisonError::into_inner) = store;
                let mut failures = 0;
                loop {
                    match self.check_session().await {
                        Ok(()) => {
                            let _ = self.advance(attempt, authenticate);
                            return;
                        }
                        // An outage must not throw away a session that may still be valid.
                        Err(error) if error.is_temporary() => {
                            wait_before_retry(&mut failures).await
                        }
                        Err(_) => break,
                    }
                    if self.check_attempt(attempt).is_err() {
                        return;
                    }
                }
                if self.check_attempt(attempt).is_err() {
                    return;
                }
                self.clear_cookie_jar();
                self.persist_cookies();
            }
            Ok(None) => {}
            Err(error) => self.record("session", &error.to_string()).await,
        }

        let credentials = match secrets::load_credentials() {
            Ok(Some(credentials)) => credentials,
            _ => {
                self.credentials_saved.store(false, Ordering::Relaxed);
                let _ = self.advance(attempt, abandon);
                return;
            }
        };
        let mut failures = 0;
        loop {
            match self.run_login(attempt, &credentials).await {
                Ok(()) | Err(CallError::Cancelled) => return,
                // Nothing was sent, so retrying cannot count as a failed attempt.
                Err(CallError::Unreachable) => wait_before_retry(&mut failures).await,
                Err(_) => {
                    let _ = self.advance(attempt, abandon);
                    return;
                }
            }
            if self.check_attempt(attempt).is_err() {
                return;
            }
        }
    }

    /// Refreshes the session for as long as the application runs.
    pub async fn keep_alive(self: Arc<Self>) {
        loop {
            tokio::select! {
                _ = sleep(Duration::from_secs(SESSION_REFRESH_SECS)) => {
                    if !self.is_authenticated() {
                        continue;
                    }
                    match self.refresh_session().await {
                        Err(error) if error.is_session_refused() => {}
                        _ => continue,
                    }
                }
                _ = self.refused.notified() => {}
            }
            if self.is_authenticated() {
                let attempt = self.begin(Phase::Resuming);
                let session = Arc::clone(&self);
                tokio::spawn(async move { session.resume(attempt).await });
            }
        }
    }

    /// Refreshes the session when the last refresh is too old.
    pub async fn ensure_fresh(&self) -> Result<(), CallError> {
        let fresh = self
            .inner()
            .last_refresh
            .is_some_and(|at| at.elapsed() < Duration::from_secs(SESSION_REFRESH_SECS));
        if fresh {
            return Ok(());
        }
        let result = self.refresh_session().await;
        if matches!(&result, Err(error) if error.is_session_refused()) {
            self.refused.notify_one();
        }
        result
    }

    /// A web call authenticated by the session cookies, without the login headers.
    pub async fn web_text(
        &self,
        topic: &str,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<String, CallError> {
        self.ensure_fresh().await?;
        let mut request = self.http.request(method, format!("{HOST}{path}"));
        if let Some(body) = body {
            request = request.json(body);
        }
        // Only a refused session refresh starts a new login: reacting to a refusal here
        // could ask for a confirmation on the phone over and over.
        self.send(topic, request, &[]).await
    }

    pub async fn web_json(
        &self,
        topic: &str,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, CallError> {
        let text = self.web_text(topic, method, path, body).await?;
        self.parse(topic, &text).await
    }

    async fn check_session(&self) -> Result<(), CallError> {
        self.refresh_session().await?;
        let account = topics::account(self).await?;
        self.remember_account(&account).await;
        Ok(())
    }

    async fn run_login(&self, attempt: u64, credentials: &Credentials) -> Result<(), CallError> {
        let secrets_sent = [credentials.phone.as_str(), credentials.pin.as_str()];
        self.clear_cookie_jar();

        let request = self
            .login_request(Method::POST, "/api/v2/auth/web/login")
            .await?
            .json(&json!({ "phoneNumber": credentials.phone, "pin": credentials.pin }));
        let body = self.send("login", request, &secrets_sent).await?;
        let answer = self.parse("login", &body).await?;
        let Some(process_id) = answer["processId"].as_str() else {
            self.record("login", "Champ attendu manquant : processId")
                .await;
            return Err(CallError::InvalidResponse);
        };
        self.check_attempt(attempt)?;

        let path = process_path(process_id);
        let mut process = self.read_process(&path, process_id).await?;
        let needs_code = process["requiredAction"] == "AUTHENTICATOR_VERIFICATION";
        let deadline = Instant::now() + login_window(&process["expiresAt"], Utc::now());
        self.advance(attempt, |inner| {
            inner.process_id = Some(process_id.to_owned());
            inner.deadline = Some(deadline);
            inner.phase = if needs_code {
                Phase::NeedsCode
            } else {
                Phase::WaitingConfirmation
            };
        })?;

        if needs_code {
            while self.inner().phase == Phase::NeedsCode {
                if Instant::now() >= deadline {
                    return Err(CallError::Timeout);
                }
                sleep(CODE_CHECK_INTERVAL).await;
                self.check_attempt(attempt)?;
            }
            process = self.read_process(&path, process_id).await?;
        }

        loop {
            match process["status"].as_str() {
                Some("CONFIRMED" | "COMPLETED") => break,
                Some("PENDING") => {}
                Some(status) => {
                    self.record("login-process", &format!("status: {status}"))
                        .await;
                    return Err(CallError::ProcessFailed(status.to_owned()));
                }
                None => {
                    self.record("login-process", "Champ attendu manquant : status")
                        .await;
                    return Err(CallError::InvalidResponse);
                }
            }
            if Instant::now() >= deadline {
                return Err(CallError::Timeout);
            }
            sleep(POLL_INTERVAL).await;
            self.check_attempt(attempt)?;
            match self.read_process(&path, process_id).await {
                Ok(next) => process = next,
                // A passing outage does not end the wait for the confirmation.
                Err(CallError::Unreachable | CallError::Network) => {}
                Err(error) => return Err(error),
            }
        }

        self.check_attempt(attempt)?;
        if let Err(error) = secrets::save_credentials(&credentials.phone, &credentials.pin) {
            self.record("login", &error.to_string()).await;
            return Err(CallError::Local);
        }
        self.credentials_saved.store(true, Ordering::Relaxed);
        self.persist_cookies();
        self.advance(attempt, |inner| {
            authenticate(inner);
            inner.last_refresh = Some(Instant::now());
        })?;
        // The login succeeded even if this call fails; the failure is already recorded.
        if let Ok(account) = topics::account(self).await {
            self.remember_account(&account).await;
        }
        Ok(())
    }

    async fn remember_account(&self, account: &Value) {
        match account["securitiesAccountNumber"].as_str() {
            Some(number) => {
                let number = number.to_owned();
                self.update(|inner| inner.securities_account = Some(number));
            }
            None => {
                // Only the field names: the values are personal data.
                let fields = account
                    .as_object()
                    .map(|object| object.keys().cloned().collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                let message = format!(
                    "Champ attendu manquant : securitiesAccountNumber ; champs reçus : {fields}"
                );
                self.record("account", &message).await;
            }
        }
    }

    async fn refresh_session(&self) -> Result<(), CallError> {
        let _guard = self.refresh_lock.lock().await;
        let attempt = self.inner().attempt;
        let request = self
            .login_request(Method::GET, "/api/v1/auth/web/session")
            .await?;
        let result = self.send("session", request, &[]).await;
        // After a logout, the cookies of a late answer must not be kept.
        if self.check_attempt(attempt).is_err() {
            if self.inner().phase == Phase::LoggedOut {
                self.clear_cookie_jar();
            }
            return Err(CallError::Cancelled);
        }
        result?;
        self.update(|inner| inner.last_refresh = Some(Instant::now()));
        self.persist_cookies();
        Ok(())
    }

    async fn read_process(&self, path: &str, process_id: &str) -> Result<Value, CallError> {
        let request = self.login_request(Method::GET, path).await?;
        let body = self.send("login-process", request, &[process_id]).await?;
        self.parse("login-process", &body).await
    }

    async fn login_request(&self, method: Method, path: &str) -> Result<RequestBuilder, CallError> {
        let headers = match self.profile().await {
            Ok(profile) => device::login_headers(&profile),
            Err(error) => Err(error),
        };
        match headers {
            Ok(headers) => Ok(self
                .http
                .request(method, format!("{HOST}{path}"))
                .headers(headers)),
            Err(error) => {
                self.record("login", &error.to_string()).await;
                Err(CallError::Local)
            }
        }
    }

    /// Sends a request and records a refusal, with `secrets_sent` removed from the message.
    async fn send(
        &self,
        topic: &str,
        request: RequestBuilder,
        secrets_sent: &[&str],
    ) -> Result<String, CallError> {
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                let kind = if error.is_connect() {
                    CallError::Unreachable
                } else {
                    CallError::Network
                };
                // An outage shows in the connection state, not in the journal of errors.
                tracing::warn!(topic, error = %error.without_url(), "no answer");
                return Err(kind);
            }
        };
        let status = response.status().as_u16();
        let body = match response.text().await {
            Ok(body) => body,
            Err(error) => {
                tracing::warn!(topic, error = %error.without_url(), "answer cut short");
                return Err(CallError::Network);
            }
        };
        if status >= 400 {
            if is_expired_session(topic, status) {
                tracing::info!(status, "the saved session is over");
            } else {
                let message = format!("HTTP {status}: {}", redact(&body, secrets_sent));
                self.record(topic, &message).await;
            }
            return Err(CallError::Refused {
                status,
                code: error_code(&body),
            });
        }
        Ok(body)
    }

    async fn parse(&self, topic: &str, body: &str) -> Result<Value, CallError> {
        match serde_json::from_str(body) {
            Ok(value) => Ok(value),
            Err(error) => {
                self.record(topic, &format!("Réponse JSON illisible : {error}"))
                    .await;
                Err(CallError::InvalidResponse)
            }
        }
    }

    async fn record(&self, topic: &str, message: &str) {
        self.errors.record_error(SOURCE, topic, message).await;
    }

    fn persist_cookies(&self) {
        let store = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = secrets::save_cookies(&store) {
            tracing::error!(%error, "could not save the session cookies");
        }
    }

    fn clear_cookie_jar(&self) {
        self.cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, inner: &Inner) {
        let next = inner.status();
        self.status.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }

    fn update(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner();
        change(&mut inner);
        self.publish(&inner);
    }

    /// Starts a new attempt, which cancels the previous one.
    fn begin(&self, phase: Phase) -> u64 {
        let mut inner = self.inner();
        inner.attempt += 1;
        inner.phase = phase;
        inner.link_up = true;
        inner.deadline = None;
        inner.process_id = None;
        inner.last_refresh = None;
        self.publish(&inner);
        inner.attempt
    }

    fn check_attempt(&self, attempt: u64) -> Result<(), CallError> {
        if self.inner().attempt == attempt {
            Ok(())
        } else {
            Err(CallError::Cancelled)
        }
    }

    /// Applies a change only if `attempt` is still the current one.
    fn advance(&self, attempt: u64, change: impl FnOnce(&mut Inner)) -> Result<(), CallError> {
        let mut inner = self.inner();
        if inner.attempt != attempt {
            return Err(CallError::Cancelled);
        }
        change(&mut inner);
        self.publish(&inner);
        Ok(())
    }
}

/// A saved session that the broker no longer takes is not a failure: Vigie signs in again by
/// itself, and the state of the connection says the rest. Written in the journal, it would still
/// ask to reconnect once that is done, until everything has been read again.
fn is_expired_session(topic: &str, status: u16) -> bool {
    topic == "session" && matches!(status, 401 | 403)
}

fn authenticate(inner: &mut Inner) {
    inner.phase = Phase::Authenticated;
    inner.link_up = true;
    inner.deadline = None;
    inner.process_id = None;
}

fn abandon(inner: &mut Inner) {
    inner.phase = Phase::LoggedOut;
    inner.deadline = None;
    inner.process_id = None;
}

async fn wait_before_retry(failures: &mut usize) {
    let seconds = RETRY_DELAYS_SECS[(*failures).min(RETRY_DELAYS_SECS.len() - 1)];
    *failures += 1;
    sleep(Duration::from_secs(seconds)).await;
}

fn process_path(process_id: &str) -> String {
    format!(
        "/api/v2/auth/web/login/processes/{}",
        urlencoding::encode(process_id)
    )
}

fn error_code(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    value["errors"][0]["errorCode"].as_str().map(str::to_owned)
}

fn redact(text: &str, secrets_sent: &[&str]) -> String {
    secrets_sent
        .iter()
        .filter(|secret| !secret.is_empty())
        .fold(text.to_owned(), |text, secret| text.replace(secret, "***"))
}

/// Time left to confirm the login. `expiresAt` is in seconds, milliseconds or ISO 8601.
fn login_window(expires_at: &Value, now: DateTime<Utc>) -> Duration {
    let expiry_millis = match expires_at {
        Value::Number(number) => {
            number
                .as_f64()
                .map(|value| if value > 1e11 { value } else { value * 1000.0 })
        }
        Value::String(text) => DateTime::parse_from_rfc3339(text)
            .ok()
            .map(|date| date.timestamp_millis() as f64),
        _ => None,
    };
    match expiry_millis {
        Some(expiry) => {
            let left = (expiry - now.timestamp_millis() as f64).max(0.0);
            Duration::from_millis(left as u64)
        }
        None => DEFAULT_LOGIN_WINDOW,
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn a_trial_forces_the_announced_state_only_on_a_copy_of_the_data() {
        for (wanted, state) in [
            ("code", ConnectionState::NeedsAuthenticatorCode),
            ("attente", ConnectionState::WaitingConfirmation),
            ("reconnexion", ConnectionState::Reconnecting),
        ] {
            assert_eq!(trial_state(true, Some(wanted)), Some(state));
            // Without `VIGIE_DATA_DIR`, it has no effect.
            assert_eq!(trial_state(false, Some(wanted)), None);
        }
        assert_eq!(trial_state(true, Some("autre")), None);
        assert_eq!(trial_state(true, None), None);
    }

    #[test]
    fn an_expired_session_is_not_a_failure() {
        assert!(is_expired_session("session", 401));
        assert!(is_expired_session("session", 403));
        assert!(!is_expired_session("session", 500));
        // Refused identifiers are one.
        assert!(!is_expired_session("login", 401));
    }

    #[test]
    fn login_window_reads_every_format_of_expires_at() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
        let in_one_minute = now.timestamp() + 60;
        let minute = Duration::from_secs(60);
        assert_eq!(login_window(&json!(in_one_minute), now), minute);
        assert_eq!(login_window(&json!(in_one_minute * 1000), now), minute);
        assert_eq!(login_window(&json!("2026-11-30T12:01:00Z"), now), minute);
        assert_eq!(login_window(&Value::Null, now), DEFAULT_LOGIN_WINDOW);
        assert_eq!(login_window(&json!(1), now), Duration::ZERO);
    }

    #[test]
    fn error_messages_never_contain_what_was_sent() {
        let body = r#"{"errors":[{"errorCode":"X","value":"+33600000000"}]}"#;
        let message = redact(body, &["+33600000000", ""]);
        assert!(!message.contains("+33600000000"));
        assert_eq!(error_code(body).as_deref(), Some("X"));
    }
}
