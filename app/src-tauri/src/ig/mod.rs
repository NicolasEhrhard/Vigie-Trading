//! The official REST API of IG (PLAN-9). Vigie only reads: every call goes through `Call`, the
//! table of what may be sent, which `read_only.rs` compares to `docs/connecteurs.md`.
//!
//! One method at a time (`turn`): the session reads one account until another is chosen, so a
//! read of an account is never interleaved with the choice of another.

pub mod link;
pub mod models;

#[cfg(test)]
mod controle;
#[cfg(test)]
pub(crate) mod faux_serveur;
#[cfg(test)]
mod read_only;

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use reqwest::Method;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::error::AppError;
use models::{
    read, Accounts, ErrorBody, Markets, OauthSessionBody, Positions, SessionBody, Transactions,
};

pub const LIVE_URL: &str = "https://api.ig.com/gateway/deal";
pub const DEMO_URL: &str = "https://demo-api.ig.com/gateway/deal";

/// The name Vigie writes IG's failures under in `app_errors`.
pub const SOURCE: &str = "IG";

/// The account the person reads: the one with real money, or the demonstration one (PLAN-9 D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Demo,
    Live,
}

impl Environment {
    /// What the vault keeps under `ig.env`.
    pub fn as_secret(self) -> &'static str {
        match self {
            Environment::Demo => "demo",
            Environment::Live => "live",
        }
    }

    pub fn of_secret(text: &str) -> Option<Self> {
        match text {
            "demo" => Some(Environment::Demo),
            "live" => Some(Environment::Live),
            _ => None,
        }
    }

    /// Value of `connections.environment`.
    pub fn as_column(self) -> &'static str {
        match self {
            Environment::Demo => "DEMO",
            Environment::Live => "LIVE",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Environment::Demo => DEMO_URL,
            Environment::Live => LIVE_URL,
        }
    }
}

/// Where the client of an environment connects. In a development build started with
/// `VIGIE_DATA_DIR` (a copy of the data, with the vault of the trials), `VIGIE_IG_URL` points it
/// to a server of the trials instead; the published version ignores both (PLAN-9 D9).
pub fn base_url(environment: Environment) -> String {
    #[cfg(debug_assertions)]
    {
        if let Some(url) = trial_url(
            std::env::var_os("VIGIE_DATA_DIR").is_some(),
            std::env::var("VIGIE_IG_URL").ok().as_deref(),
        ) {
            return url;
        }
    }
    environment.url().to_owned()
}

/// The address of the trials: only for a copy of the data, and only a local address, so that a
/// slip can never send identifiers elsewhere.
#[cfg(any(debug_assertions, test))]
fn trial_url(copy_of_the_data: bool, wanted: Option<&str>) -> Option<String> {
    let url = wanted?.trim();
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|start| {
            url.strip_prefix(start).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(':') || rest.starts_with('/')
            })
        });
    (copy_of_the_data && local).then(|| url.to_owned())
}

/// What Vigie asks of IG per minute at most, over the whole connection (PLAN-9 D10).
const CALLS_PER_MINUTE: usize = 10;
/// The wait before asking again after IG says its quota is spent; doubled each time.
const QUOTA_WAIT: Duration = Duration::from_secs(30);
const QUOTA_TRIES: u32 = 3;
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// Transactions per page, and the most pages one read follows.
const PAGE_SIZE: usize = 100;
const MAX_PAGES: u32 = 500;
/// The most pages of candles one read follows.
const PRICE_PAGES: u32 = 10;
/// What is said when IG grants no more history for the week.
pub const HISTORY_SPENT: &str =
    "IG n'accorde plus d'historique cette semaine : le quota de ta clé est atteint.";
/// IG answers for at most this many markets in one call.
const MARKETS_PER_CALL: usize = 50;

/// Every call Vigie may send to IG. Nothing else is sent: adding one fails the read-only test
/// until `docs/connecteurs.md` lists it with its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// Opens the session. Sends the identifier and the password; places no order.
    Login,
    /// Opens the session by the third version, which names the account on each call instead of
    /// taking the default one. Sends the same two things; places no order.
    LoginOauth,
    /// Chooses the account the session reads. Places no order and changes nothing at the account.
    ChooseAccount,
    Accounts,
    Positions,
    Transactions,
    Markets,
    /// The markets whose name holds a text the person typed (PLAN-17 D16).
    MarketSearch,
    /// The candles of one market.
    Prices,
}

impl Call {
    pub const ALL: [Call; 9] = [
        Call::Login,
        Call::LoginOauth,
        Call::ChooseAccount,
        Call::Accounts,
        Call::Positions,
        Call::Transactions,
        Call::Markets,
        Call::MarketSearch,
        Call::Prices,
    ];

    pub fn method(self) -> Method {
        match self {
            Call::Login | Call::LoginOauth => Method::POST,
            Call::ChooseAccount => Method::PUT,
            Call::Accounts
            | Call::Positions
            | Call::Transactions
            | Call::Markets
            | Call::MarketSearch
            | Call::Prices => Method::GET,
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Call::Login | Call::LoginOauth | Call::ChooseAccount => "/session",
            Call::Accounts => "/accounts",
            Call::Positions => "/positions",
            Call::Transactions => "/history/transactions",
            Call::Markets | Call::MarketSearch => "/markets",
            Call::Prices => "/prices/{epic}",
        }
    }

    /// The version of the call, sent in the `Version` header.
    pub fn version(self) -> &'static str {
        match self {
            Call::Login | Call::Positions | Call::Transactions | Call::Markets => "2",
            Call::LoginOauth | Call::Prices => "3",
            Call::ChooseAccount | Call::Accounts | Call::MarketSearch => "1",
        }
    }
}

/// What opens a session. Never printed, never logged.
#[derive(Clone)]
pub struct Credentials {
    pub api_key: String,
    pub identifier: String,
    pub password: String,
    /// The number of the account to read, when the person gave it. Needed when IG refuses the
    /// account it opens on: the third version names the account on each call, and IG answers
    /// nothing useful for the list of the accounts without one.
    pub account: Option<String>,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credentials(..)")
    }
}

/// Spreads the calls of a minute: at most `max` in any `window`.
#[derive(Debug)]
pub struct Budget {
    max: usize,
    window: Duration,
    sent: VecDeque<Instant>,
}

impl Budget {
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            sent: VecDeque::new(),
        }
    }

    /// Books a call and says how long to wait before sending it.
    pub fn reserve(&mut self, now: Instant) -> Duration {
        while self
            .sent
            .front()
            .is_some_and(|sent| *sent + self.window <= now)
        {
            self.sent.pop_front();
        }
        let at = if self.sent.len() < self.max {
            now
        } else {
            // The slot of the call `max` places back frees when that one leaves the window.
            self.sent[self.sent.len() - self.max] + self.window
        };
        self.sent.push_back(at.max(now));
        at.saturating_duration_since(now)
    }
}

/// How the client paces itself. The tests shorten it.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub calls_per_minute: usize,
    pub quota_wait: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            calls_per_minute: CALLS_PER_MINUTE,
            quota_wait: QUOTA_WAIT,
        }
    }
}

#[derive(Debug, Default)]
struct Tokens {
    cst: Option<String>,
    security: Option<String>,
    /// The access token of the third version, and when it stops being good.
    bearer: Option<String>,
    expires_at: Option<Instant>,
    /// The account the session reads now.
    account: Option<String>,
}

/// What a call answered.
struct Reply {
    json: Value,
    cst: Option<String>,
    security: Option<String>,
}

/// Why a call failed, before it becomes an `AppError`.
enum Failure {
    /// The tokens are no longer good: log in again. Holds what IG said, for the sentence.
    Unauthorized(String),
    Quota,
    /// The points of history IG grants for the week are spent: waiting would not give more.
    HistorySpent,
    /// IG refuses the account the session opened on (a share dealing one): the sentence says so.
    DefaultAccount(AppError),
    Other(AppError),
}

fn refused(message: impl Into<String>) -> AppError {
    AppError::Market {
        source: SOURCE.to_owned(),
        message: message.into(),
    }
}

/// A client of the API of IG, for one connection.
pub struct IgClient {
    http: reqwest::Client,
    base: String,
    credentials: Credentials,
    settings: Settings,
    tokens: Mutex<Tokens>,
    /// Whether the session is the third version: set once IG has refused the default account of
    /// the second, and kept for the life of the client.
    oauth: AtomicBool,
    budget: Mutex<Budget>,
    /// Held by each public method for its whole duration.
    turn: Mutex<()>,
}

/// The HTTP client of the connection: follows the system proxy like the rest of Vigie.
pub fn http_client() -> Result<reqwest::Client, AppError> {
    Ok(reqwest::Client::builder().timeout(HTTP_TIMEOUT).build()?)
}

impl IgClient {
    pub fn new(http: reqwest::Client, base: &str, credentials: Credentials) -> Self {
        Self::with_settings(http, base, credentials, Settings::default())
    }

    pub fn with_settings(
        http: reqwest::Client,
        base: &str,
        credentials: Credentials,
        settings: Settings,
    ) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            credentials,
            settings,
            tokens: Mutex::new(Tokens::default()),
            oauth: AtomicBool::new(false),
            budget: Mutex::new(Budget::new(
                settings.calls_per_minute,
                Duration::from_secs(60),
            )),
            turn: Mutex::new(()),
        }
    }

    /// Opens the session. Returns the account it reads first.
    pub async fn login(&self) -> Result<SessionBody, AppError> {
        let _turn = self.turn.lock().await;
        self.open_session().await
    }

    /// The accounts of the client, with their figures.
    pub async fn accounts(&self) -> Result<Accounts, AppError> {
        let _turn = self.turn.lock().await;
        read(self.read(Call::Accounts, &[], None).await?)
    }

    /// The open positions of one account.
    pub async fn positions(&self, account: &str) -> Result<Positions, AppError> {
        let _turn = self.turn.lock().await;
        self.choose(account).await?;
        read(self.read(Call::Positions, &[], None).await?)
    }

    /// The history of one account between two days, every page of it.
    pub async fn transactions(
        &self,
        account: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<models::Transaction>, AppError> {
        let _turn = self.turn.lock().await;
        self.choose(account).await?;
        let mut found = Vec::new();
        for page in 1..=MAX_PAGES {
            let query = [
                ("type", "ALL".to_owned()),
                ("from", format!("{}T00:00:00", from.format("%Y-%m-%d"))),
                ("to", format!("{}T23:59:59", to.format("%Y-%m-%d"))),
                ("pageSize", PAGE_SIZE.to_string()),
                ("pageNumber", page.to_string()),
            ];
            let read_page: Transactions = read(self.read(Call::Transactions, &query, None).await?)?;
            let pages = read_page
                .metadata
                .as_ref()
                .map_or(1, |metadata| metadata.page_data.total_pages);
            found.extend(read_page.transactions);
            if page >= pages {
                break;
            }
        }
        Ok(found)
    }

    /// The last `points` candles of a market. `resolution` is one of IG's (`MINUTE`, `DAY`…).
    pub async fn history(
        &self,
        epic: &str,
        resolution: &str,
        points: u32,
    ) -> Result<Vec<models::PricePoint>, AppError> {
        let read = self
            .history_with_allowance(epic, resolution, points)
            .await?;
        Ok(read.0)
    }

    /// The same, with what IG says is left of the history it grants for the week.
    pub async fn history_with_allowance(
        &self,
        epic: &str,
        resolution: &str,
        points: u32,
    ) -> Result<(Vec<models::PricePoint>, Option<models::Allowance>), AppError> {
        // It goes in the path: nothing but the letters of a code of market.
        if epic.is_empty()
            || !epic
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(AppError::Invalid(format!("marché IG inconnu : {epic}")));
        }
        let _turn = self.turn.lock().await;
        let mut found = Vec::new();
        let mut allowance = None;
        for page in 1..=PRICE_PAGES {
            let query = [
                ("epic", epic.to_owned()),
                ("resolution", resolution.to_owned()),
                ("max", points.to_string()),
                ("pageSize", points.to_string()),
                ("pageNumber", page.to_string()),
            ];
            let read_page: models::Prices = read(self.read(Call::Prices, &query, None).await?)?;
            let pages = read_page
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.page_data.as_ref())
                .map_or(1, |data| data.total_pages);
            found.extend(read_page.prices);
            allowance = read_page.metadata.and_then(|metadata| metadata.allowance);
            if page >= pages {
                break;
            }
        }
        Ok((found, allowance))
    }

    /// The prices of some markets, in as few calls as IG allows.
    pub async fn markets(&self, epics: &[String]) -> Result<Vec<models::MarketDetail>, AppError> {
        let _turn = self.turn.lock().await;
        let mut found = Vec::new();
        for chunk in epics.chunks(MARKETS_PER_CALL) {
            let query = [
                ("epics", chunk.join(",")),
                ("filter", "SNAPSHOT_ONLY".to_owned()),
            ];
            let markets: Markets = read(self.read(Call::Markets, &query, None).await?)?;
            found.extend(markets.market_details);
        }
        Ok(found)
    }

    /// What IG asks for some markets: margin rate, smallest size, currencies (PLAN-17 D13).
    pub async fn market_rules(
        &self,
        epics: &[String],
    ) -> Result<Vec<models::MarketRules>, AppError> {
        let _turn = self.turn.lock().await;
        let mut found = Vec::new();
        for chunk in epics.chunks(MARKETS_PER_CALL) {
            let query = [("epics", chunk.join(",")), ("filter", "ALL".to_owned())];
            let page: models::MarketRulesPage =
                read(self.read(Call::Markets, &query, None).await?)?;
            found.extend(page.market_details);
        }
        Ok(found)
    }

    /// The markets whose name holds `term`, which is what the person typed.
    pub async fn search(&self, term: &str) -> Result<Vec<models::FoundMarket>, AppError> {
        let term = term.trim();
        if term.is_empty() {
            return Ok(Vec::new());
        }
        let _turn = self.turn.lock().await;
        let query = [("searchTerm", term.to_owned())];
        let found: models::FoundMarkets = read(self.read(Call::MarketSearch, &query, None).await?)?;
        Ok(found.markets)
    }

    /// Makes the session read `account`, unless it already does.
    async fn choose(&self, account: &str) -> Result<(), AppError> {
        if self.needs_session().await {
            self.open_session().await?;
        }
        if self.tokens.lock().await.account.as_deref() == Some(account) {
            return Ok(());
        }
        // The third version names the account on each call: nothing to change at IG.
        if self.oauth.load(Ordering::Relaxed) {
            self.tokens.lock().await.account = Some(account.to_owned());
            return Ok(());
        }
        self.read(
            Call::ChooseAccount,
            &[],
            Some(json!({ "accountId": account, "defaultAccount": false })),
        )
        .await?;
        self.tokens.lock().await.account = Some(account.to_owned());
        Ok(())
    }

    /// Whether a session has to be opened before the next call: none yet, or the access token
    /// of the third version is about to stop being good.
    async fn needs_session(&self) -> bool {
        let tokens = self.tokens.lock().await;
        if self.oauth.load(Ordering::Relaxed) {
            return match (&tokens.bearer, tokens.expires_at) {
                (Some(_), Some(until)) => Instant::now() >= until,
                _ => true,
            };
        }
        tokens.cst.is_none()
    }

    /// Opens the session: by the second version, and by the third when IG refuses the account it
    /// opens on (a share dealing one), which the third version lets Vigie leave aside.
    async fn open_session(&self) -> Result<SessionBody, AppError> {
        let previous = {
            let mut tokens = self.tokens.lock().await;
            let account = tokens.account.take();
            *tokens = Tokens::default();
            account
        };
        if !self.oauth.load(Ordering::Relaxed) {
            match self.open_classic().await {
                Ok(body) => return Ok(body),
                // Without the number of an account to name, the third version has nothing to offer.
                Err(Failure::DefaultAccount(first)) if self.credentials.account.is_none() => {
                    return Err(first);
                }
                Err(Failure::DefaultAccount(first)) => {
                    return match self.open_oauth(None).await {
                        Ok(body) => {
                            self.oauth.store(true, Ordering::Relaxed);
                            Ok(body)
                        }
                        // The refusal that matters is the first: it says what to change.
                        Err(_) => Err(first),
                    };
                }
                Err(other) => return Err(self.failed(other)),
            }
        }
        self.open_oauth(previous)
            .await
            .map_err(|failure| self.failed(failure))
    }

    async fn open_classic(&self) -> Result<SessionBody, Failure> {
        let reply = self.login_call(Call::Login).await?;
        let body: SessionBody = read(reply.json).map_err(Failure::Other)?;
        let mut tokens = self.tokens.lock().await;
        tokens.cst = reply.cst;
        tokens.security = reply.security;
        if tokens.cst.is_none() || tokens.security.is_none() {
            return Err(Failure::Other(refused(
                "IG n'a pas ouvert la session (jetons absents).",
            )));
        }
        tokens.account = Some(body.current_account_id.clone());
        Ok(body)
    }

    /// The third version: an access token for a minute, and the account named on each call.
    async fn open_oauth(&self, previous: Option<String>) -> Result<SessionBody, Failure> {
        let reply = self.login_call(Call::LoginOauth).await?;
        let body: OauthSessionBody = read(reply.json).map_err(Failure::Other)?;
        let seconds = body
            .oauth_token
            .expires_in
            .as_deref()
            .and_then(|text| text.parse::<u64>().ok())
            .unwrap_or(60);
        let mut tokens = self.tokens.lock().await;
        tokens.bearer = Some(body.oauth_token.access_token);
        // A margin: a call that starts just before the end would fail on the way.
        tokens.expires_at = Some(Instant::now() + Duration::from_secs(seconds.saturating_sub(10)));
        // The one IG opened on is the refused one: naming it, or none, makes IG fail on the list
        // of the accounts. The one that was being read, else the one the person gave.
        tokens.account = previous.or_else(|| self.credentials.account.clone());
        Ok(SessionBody {
            current_account_id: body.account_id,
            account_type: None,
            currency_iso_code: None,
            dealing_enabled: None,
        })
    }

    async fn login_call(&self, call: Call) -> Result<Reply, Failure> {
        self.raw(
            call,
            &[],
            Some(json!({
                "identifier": self.credentials.identifier,
                "password": self.credentials.password,
            })),
        )
        .await
    }

    /// A call that needs the session. If the tokens have expired, logs in again, chooses the
    /// account that was being read, and sends the call once more.
    async fn read(
        &self,
        call: Call,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Value, AppError> {
        if self.needs_session().await {
            self.open_session().await?;
        }
        match self.raw(call, query, body.clone()).await {
            Ok(reply) => Ok(reply.json),
            Err(Failure::Unauthorized(_)) => {
                let wanted = self.tokens.lock().await.account.clone();
                let session = self.open_session().await?;
                let account = wanted.filter(|id| *id != session.current_account_id);
                // The third version names the account on each call: nothing to choose again.
                if let Some(account) = account.filter(|_| !self.oauth.load(Ordering::Relaxed)) {
                    self.raw(
                        Call::ChooseAccount,
                        &[],
                        Some(json!({ "accountId": account, "defaultAccount": false })),
                    )
                    .await
                    .map_err(|failure| self.failed(failure))?;
                    self.tokens.lock().await.account = Some(account);
                }
                self.raw(call, query, body)
                    .await
                    .map(|reply| reply.json)
                    .map_err(|failure| self.failed(failure))
            }
            Err(failure) => Err(self.failed(failure)),
        }
    }

    fn failed(&self, failure: Failure) -> AppError {
        match failure {
            Failure::Unauthorized(said) => {
                refused(format!("IG a refusé la session : reconnecte-toi ({said})."))
            }
            Failure::DefaultAccount(error) => error,
            Failure::Quota => {
                refused("IG limite le nombre de requêtes : Vigie réessaiera plus tard.")
            }
            Failure::HistorySpent => refused(HISTORY_SPENT),
            Failure::Other(error) => error,
        }
    }

    /// Sends one call, spaced by the budget, and waits and tries again when IG says its quota is
    /// spent. The only place that sends anything to IG.
    async fn raw(
        &self,
        call: Call,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Reply, Failure> {
        let mut wait = self.settings.quota_wait;
        for attempt in 0..QUOTA_TRIES {
            let pause = self.budget.lock().await.reserve(Instant::now());
            if !pause.is_zero() {
                tokio::time::sleep(pause).await;
            }
            // A name of the path in braces takes its value from the query.
            let mut path = call.path().to_owned();
            let mut asked = Vec::with_capacity(query.len());
            for (name, value) in query {
                let place = format!("{{{name}}}");
                if path.contains(&place) {
                    path = path.replace(&place, &urlencoding::encode(value));
                } else {
                    asked.push((*name, value.clone()));
                }
            }
            let url = format!("{}{}{}", self.base, path, query_string(&asked));
            let mut request = self
                .http
                .request(call.method(), url)
                .header("X-IG-API-KEY", &self.credentials.api_key)
                .header("Accept", "application/json; charset=UTF-8")
                .header("Version", call.version());
            if !matches!(call, Call::Login | Call::LoginOauth) {
                let tokens = self.tokens.lock().await;
                if let (Some(cst), Some(security)) = (&tokens.cst, &tokens.security) {
                    request = request
                        .header("CST", cst)
                        .header("X-SECURITY-TOKEN", security);
                }
                if let Some(bearer) = &tokens.bearer {
                    request = request.header("Authorization", format!("Bearer {bearer}"));
                    if let Some(account) = &tokens.account {
                        request = request.header("IG-ACCOUNT-ID", account);
                    }
                }
            }
            if let Some(body) = &body {
                request = request.json(body);
            }
            let response = request
                .send()
                .await
                .map_err(|error| Failure::Other(error.into()))?;
            let status = response.status();
            let header = |name: &str| {
                response
                    .headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            };
            let (cst, security) = (header("CST"), header("X-SECURITY-TOKEN"));
            let text = response
                .text()
                .await
                .map_err(|error| Failure::Other(error.into()))?;
            if status.is_success() {
                // Choosing another account gives a new token, and ends the one before.
                if matches!(call, Call::ChooseAccount) {
                    let mut tokens = self.tokens.lock().await;
                    if cst.is_some() {
                        tokens.cst.clone_from(&cst);
                    }
                    if security.is_some() {
                        tokens.security.clone_from(&security);
                    }
                }
                let json = if text.trim().is_empty() {
                    Value::Null
                } else {
                    serde_json::from_str(&text).map_err(|error| {
                        Failure::Other(refused(format!("Réponse d'IG illisible : {error}")))
                    })?
                };
                return Ok(Reply {
                    json,
                    cst,
                    security,
                });
            }
            let code = serde_json::from_str::<ErrorBody>(&text)
                .ok()
                .and_then(|body| body.error_code)
                .unwrap_or_default();
            if code.contains("historical-data-allowance") {
                return Err(Failure::HistorySpent);
            }
            if code.contains("exceeded") {
                if attempt + 1 < QUOTA_TRIES {
                    tokio::time::sleep(wait).await;
                    wait *= 2;
                    continue;
                }
                return Err(Failure::Quota);
            }
            // A refusal of the account itself is not an expired session: logging in again would
            // only hide IG's reason.
            if code.contains("stockbroking") {
                let error = refused(describe(status.as_u16(), &code));
                return Err(if matches!(call, Call::Login) {
                    Failure::DefaultAccount(error)
                } else {
                    Failure::Other(error)
                });
            }
            if !matches!(call, Call::Login | Call::LoginOauth)
                && (status.as_u16() == 401 || code == "error.security.client-token-invalid")
            {
                return Err(Failure::Unauthorized(
                    format!("{} {code}", status.as_u16()).trim().to_owned(),
                ));
            }
            return Err(Failure::Other(refused(describe(status.as_u16(), &code))));
        }
        Err(Failure::Quota)
    }
}

/// `?name=value&…`, encoded; empty when there is nothing to ask.
fn query_string(query: &[(&str, String)]) -> String {
    if query.is_empty() {
        return String::new();
    }
    let pairs: Vec<String> = query
        .iter()
        .map(|(name, value)| format!("{name}={}", urlencoding::encode(value)))
        .collect();
    format!("?{}", pairs.join("&"))
}

/// The sentence for a refusal. `code` is IG's own public error code, never what Vigie sent.
fn describe(status: u16, code: &str) -> String {
    let tail = if code.is_empty() {
        String::new()
    } else {
        format!(" ({code})")
    };
    if code == "error.security.invalid-details" {
        return format!("IG refuse l'identifiant ou le mot de passe{tail}.");
    }
    if code.contains("stockbroking") {
        return format!(
            "IG refuse un compte d'actions (courtage) : l'API d'IG ne lit que les comptes CFD et spread betting. Deux remèdes : mets ton compte CFD ou spread betting en vue par défaut dans les paramètres d'IG, ou saisis (ou vérifie) le numéro de ce compte dans le formulaire, pour que Vigie le nomme à IG{tail}."
        );
    }
    if code.contains("api-key") {
        return format!(
            "IG refuse la clé d'API : vérifie qu'elle est active et de l'environnement choisi (démo ou réel){tail}."
        );
    }
    match status {
        401 | 403 => format!(
            "IG refuse l'accès à l'API pour ce compte. Vérifie ta clé d'API et son environnement (démo ou réel){tail}."
        ),
        _ => format!("IG ne répond pas correctement (code {status}){tail}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use faux_serveur::{FauxServeur, Reply as FauxReply};

    fn credentials() -> Credentials {
        Credentials {
            api_key: "CLE-FICTIVE".into(),
            identifier: "identifiant-fictif".into(),
            password: "mot-de-passe-fictif".into(),
            account: None,
        }
    }

    fn client(server: &FauxServeur) -> IgClient {
        client_of(server, credentials())
    }

    /// A client of a login whose number of account is known.
    fn client_naming(server: &FauxServeur, account: &str) -> IgClient {
        client_of(
            server,
            Credentials {
                account: Some(account.to_owned()),
                ..credentials()
            },
        )
    }

    fn client_of(server: &FauxServeur, credentials: Credentials) -> IgClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        IgClient::with_settings(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            &server.url,
            credentials,
            Settings {
                calls_per_minute: 1000,
                quota_wait: Duration::from_millis(1),
            },
        )
    }

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn the_budget_spreads_the_calls_of_a_minute() {
        let start = Instant::now();
        let mut budget = Budget::new(3, Duration::from_secs(60));
        for _ in 0..3 {
            assert_eq!(budget.reserve(start), Duration::ZERO);
        }
        // The fourth waits for the first to leave the minute.
        assert_eq!(budget.reserve(start), Duration::from_secs(60));
        // Ten seconds later, the fifth still waits for the second's slot.
        let later = start + Duration::from_secs(10);
        assert_eq!(budget.reserve(later), Duration::from_secs(50));
        // After two minutes, everything has left the window.
        let much_later = start + Duration::from_secs(200);
        assert_eq!(budget.reserve(much_later), Duration::ZERO);
    }

    #[test]
    fn credentials_are_never_printed() {
        let shown = format!("{:?}", credentials());
        for secret in ["CLE-FICTIVE", "identifiant-fictif", "mot-de-passe-fictif"] {
            assert!(!shown.contains(secret));
        }
    }

    #[tokio::test]
    async fn logs_in_then_reads_accounts_positions_history_and_markets() {
        let server = FauxServeur::standard().await;
        let ig = client(&server);
        let session = ig.login().await.unwrap();
        assert_eq!(session.current_account_id, "AAAAA");
        assert_eq!(ig.accounts().await.unwrap().accounts.len(), 2);
        // The account the session already reads is not chosen again.
        assert_eq!(ig.positions("AAAAA").await.unwrap().positions.len(), 2);
        let history = ig
            .transactions("AAAAA", day("2026-12-01"), day("2026-12-18"))
            .await
            .unwrap();
        assert_eq!(history.len(), 3);
        let epics = vec![
            "XX.D.FICTIF.A.IP".to_owned(),
            "XX.D.FICTIF.B.CASH".to_owned(),
        ];
        assert_eq!(ig.markets(&epics).await.unwrap().len(), 2);

        let seen = server.seen();
        // Only what the list allows, and the key and the tokens where they belong.
        for call in &seen {
            assert!(
                Call::ALL
                    .iter()
                    .any(|allowed| allowed.method().as_str() == call.method
                        && allowed.path() == call.path),
                "{} {}",
                call.method,
                call.path
            );
            assert_eq!(call.header("x-ig-api-key"), Some("CLE-FICTIVE"));
            if call.path != "/session" || call.method != "POST" {
                assert_eq!(call.header("cst"), Some("cst-1"));
                assert_eq!(call.header("x-security-token"), Some("jeton-1"));
            } else {
                assert_eq!(call.header("cst"), None);
            }
        }
        let methods: Vec<&str> = seen.iter().map(|call| call.method.as_str()).collect();
        assert_eq!(methods, ["POST", "GET", "GET", "GET", "GET"]);
        let history = &seen[3];
        assert_eq!(history.header("version"), Some("2"));
        assert!(history.query.contains("type=ALL"));
        assert!(history.query.contains("from=2026-12-01T00%3A00%3A00"));
    }

    #[tokio::test]
    async fn another_account_is_chosen_without_becoming_the_default() {
        let server = FauxServeur::standard().await;
        let ig = client(&server);
        ig.positions("BBBBB").await.unwrap();
        ig.positions("BBBBB").await.unwrap();
        let seen = server.seen();
        let chosen: Vec<_> = seen.iter().filter(|call| call.method == "PUT").collect();
        assert_eq!(chosen.len(), 1);
        let body: Value = serde_json::from_str(&chosen[0].body).unwrap();
        assert_eq!(body["accountId"], "BBBBB");
        assert_eq!(body["defaultAccount"], false);
        // Login, the choice, then two reads.
        assert_eq!(seen.len(), 4);
    }

    #[tokio::test]
    async fn the_password_travels_only_in_the_login() {
        let server = FauxServeur::standard().await;
        let ig = client(&server);
        ig.accounts().await.unwrap();
        ig.positions("BBBBB").await.unwrap();
        for call in server.seen() {
            let sends_it = call.body.contains("mot-de-passe-fictif");
            assert_eq!(sends_it, call.method == "POST" && call.path == "/session");
            assert!(!call.query.contains("mot-de-passe"));
        }
    }

    #[tokio::test]
    async fn a_share_dealing_account_is_named_not_taken_for_an_expired_session() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/positions",
            vec![FauxReply::json(
                401,
                r#"{"errorCode":"error.public-api.failure.stockbroking-not-supported"}"#,
            )],
        );
        let ig = client(&server);
        let error = ig.positions("BBBBB").await.unwrap_err().to_string();
        assert!(error.contains("compte d'actions"), "{error}");
        assert!(error.contains("stockbroking-not-supported"), "{error}");
        // No second login: the refusal is about the account.
        let logins = server
            .seen()
            .iter()
            .filter(|call| call.method == "POST" && call.path == "/session")
            .count();
        assert_eq!(logins, 1);
    }

    const SHARE_DEALING: &str =
        r#"{"errorCode":"error.public-api.failure.stockbroking-not-supported"}"#;

    fn oauth_session(expires_in: &str) -> FauxReply {
        FauxReply::json(
            200,
            &format!(
                r#"{{"accountId":"SSSSS","clientId":"1","oauthToken":{{"access_token":"acces-1","refresh_token":"renouveau-1","scope":"profile","token_type":"Bearer","expires_in":"{expires_in}"}}}}"#
            ),
        )
    }

    fn logins(server: &FauxServeur) -> Vec<String> {
        server
            .seen()
            .iter()
            .filter(|call| call.method == "POST" && call.path == "/session")
            .map(|call| call.header("version").unwrap_or("").to_owned())
            .collect()
    }

    #[tokio::test]
    async fn a_refused_default_account_opens_a_third_version_session_that_names_the_account() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(401, SHARE_DEALING), oauth_session("60")],
        );
        let ig = client_naming(&server, "BBBBB");
        let session = ig.login().await.unwrap();
        assert_eq!(session.current_account_id, "SSSSS");
        assert_eq!(logins(&server), ["2", "3"]);

        ig.accounts().await.unwrap();
        // Another account is named on the call: nothing is changed at IG.
        ig.positions("AAAAA").await.unwrap();
        let seen = server.seen();
        assert!(seen.iter().all(|call| call.method != "PUT"));
        let reads: Vec<_> = seen.iter().filter(|call| call.method == "GET").collect();
        assert_eq!(reads.len(), 2);
        for call in &reads {
            assert_eq!(call.header("authorization"), Some("Bearer acces-1"));
            assert_eq!(call.header("cst"), None);
        }
        // The list of the accounts names the one the person gave, never the refused one.
        assert_eq!(reads[0].header("ig-account-id"), Some("BBBBB"));
        assert_eq!(reads[1].header("ig-account-id"), Some("AAAAA"));
    }

    #[tokio::test]
    async fn the_third_version_opens_again_when_the_access_token_is_spent() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(401, SHARE_DEALING), oauth_session("5")],
        );
        let ig = client_naming(&server, "BBBBB");
        ig.login().await.unwrap();
        // The token is spent as soon as it is given: each read opens a session again, on the
        // account that was being read.
        ig.positions("BBBBB").await.unwrap();
        let seen = server.seen();
        let read = seen.iter().rfind(|call| call.path == "/positions").unwrap();
        assert_eq!(read.header("ig-account-id"), Some("BBBBB"));
        assert!(logins(&server).len() >= 4, "{:?}", logins(&server));
        assert!(seen.iter().all(|call| call.method != "PUT"));
    }

    #[tokio::test]
    async fn when_both_versions_refuse_the_first_reason_is_the_one_told() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(401, SHARE_DEALING)],
        );
        let ig = client_naming(&server, "BBBBB");
        let error = ig.login().await.unwrap_err().to_string();
        assert!(error.contains("compte d'actions"), "{error}");
        assert_eq!(logins(&server), ["2", "3"]);
    }

    #[tokio::test]
    async fn a_session_refused_again_says_what_ig_said() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(401, SHARE_DEALING), oauth_session("60")],
        );
        server.route(
            "GET",
            "/accounts",
            vec![FauxReply::json(
                401,
                r#"{"errorCode":"error.security.account-token-invalid"}"#,
            )],
        );
        let ig = client_naming(&server, "BBBBB");
        ig.login().await.unwrap();
        let error = ig.accounts().await.unwrap_err().to_string();
        assert!(error.contains("reconnecte-toi"), "{error}");
        assert!(
            error.contains("401 error.security.account-token-invalid"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn without_a_number_of_account_the_third_version_is_not_tried() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(401, SHARE_DEALING), oauth_session("60")],
        );
        let ig = client(&server);
        let error = ig.login().await.unwrap_err().to_string();
        assert!(error.contains("numéro de ce compte"), "{error}");
        assert_eq!(logins(&server), ["2"]);
    }

    #[tokio::test]
    async fn expired_tokens_log_in_again_and_read_the_same_account() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/positions",
            vec![
                FauxReply::json(
                    401,
                    r#"{"errorCode":"error.security.client-token-invalid"}"#,
                ),
                FauxReply::sample(200, "positions.json"),
            ],
        );
        server.route(
            "POST",
            "/session",
            vec![
                FauxReply::sample(200, "session.json")
                    .with("CST", "cst-1")
                    .with("X-SECURITY-TOKEN", "jeton-1"),
                FauxReply::sample(200, "session.json")
                    .with("CST", "cst-2")
                    .with("X-SECURITY-TOKEN", "jeton-2"),
            ],
        );
        let ig = client(&server);
        // The second account: it is chosen, the tokens expire, and it is chosen again.
        let positions = ig.positions("BBBBB").await.unwrap();
        assert_eq!(positions.positions.len(), 2);
        let seen = server.seen();
        let signature: Vec<String> = seen
            .iter()
            .map(|call| format!("{} {}", call.method, call.path))
            .collect();
        assert_eq!(
            signature,
            [
                "POST /session",
                "PUT /session",
                "GET /positions",
                "POST /session",
                "PUT /session",
                "GET /positions",
            ]
        );
        assert_eq!(seen[5].header("cst"), Some("cst-2"));
    }

    #[tokio::test]
    async fn a_spent_quota_waits_and_tries_again_then_gives_up() {
        let server = FauxServeur::standard().await;
        let quota = r#"{"errorCode":"error.public-api.exceeded-account-allowance"}"#;
        server.route(
            "GET",
            "/accounts",
            vec![
                FauxReply::json(403, quota),
                FauxReply::sample(200, "accounts.json"),
            ],
        );
        let ig = client(&server);
        assert_eq!(ig.accounts().await.unwrap().accounts.len(), 2);

        let server = FauxServeur::standard().await;
        server.route("GET", "/accounts", vec![FauxReply::json(403, quota)]);
        let ig = client(&server);
        let error = ig.accounts().await.unwrap_err().to_string();
        assert!(error.contains("limite le nombre de requêtes"), "{error}");
        // Three tries, no more.
        let tries = server
            .seen()
            .iter()
            .filter(|call| call.path == "/accounts")
            .count();
        assert_eq!(tries, 3);
    }

    #[tokio::test]
    async fn a_refused_login_says_what_to_check_and_repeats_nothing_secret() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(
                401,
                r#"{"errorCode":"error.security.invalid-details"}"#,
            )],
        );
        let ig = client(&server);
        let error = ig.login().await.unwrap_err().to_string();
        assert!(error.contains("identifiant ou le mot de passe"), "{error}");
        for secret in ["CLE-FICTIVE", "identifiant-fictif", "mot-de-passe-fictif"] {
            assert!(!error.contains(secret), "{error}");
        }

        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(
                403,
                r#"{"errorCode":"error.public-api.failure.kyc.required"}"#,
            )],
        );
        let error = client(&server).login().await.unwrap_err().to_string();
        assert!(error.contains("refuse l'accès à l'API"), "{error}");

        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::json(
                403,
                r#"{"errorCode":"error.security.api-key-invalid"}"#,
            )],
        );
        let error = client(&server).login().await.unwrap_err().to_string();
        assert!(error.contains("clé d'API"), "{error}");
    }

    #[tokio::test]
    async fn a_login_without_tokens_is_refused() {
        let server = FauxServeur::standard().await;
        server.route(
            "POST",
            "/session",
            vec![FauxReply::sample(200, "session.json")],
        );
        let error = client(&server).login().await.unwrap_err().to_string();
        assert!(error.contains("jetons absents"), "{error}");
    }

    #[tokio::test]
    async fn history_follows_its_pages() {
        let server = FauxServeur::standard().await;
        let page = |number: u32, id: &str| {
            let text = format!(
                r#"{{"transactions":[{{"date":"2026/12/01","dateUtc":"2026-12-01T10:00:00","instrumentName":"Marché fictif A","period":"DFB","profitAndLoss":"E1.00","transactionType":"DEAL","reference":"{id}","cashTransaction":false}}],"metadata":{{"pageData":{{"pageNumber":{number},"pageSize":1,"totalPages":2}},"size":2}}}}"#
            );
            FauxReply::json(200, &text)
        };
        server.route(
            "GET",
            "/history/transactions",
            vec![page(1, "P1"), page(2, "P2")],
        );
        let found = client(&server)
            .transactions("AAAAA", day("2026-12-01"), day("2026-12-18"))
            .await
            .unwrap();
        let references: Vec<&str> = found.iter().map(|t| t.reference.as_str()).collect();
        assert_eq!(references, ["P1", "P2"]);
    }

    #[tokio::test]
    async fn markets_are_asked_fifty_at_a_time() {
        let server = FauxServeur::standard().await;
        let epics: Vec<String> = (0..120).map(|n| format!("XX.{n}")).collect();
        client(&server).markets(&epics).await.unwrap();
        let calls: Vec<_> = server
            .seen()
            .into_iter()
            .filter(|call| call.path == "/markets")
            .collect();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].query.contains("filter=SNAPSHOT_ONLY"));
    }

    #[tokio::test]
    async fn the_tokens_given_with_another_account_replace_the_old_ones() {
        let server = FauxServeur::standard().await;
        server.route(
            "PUT",
            "/session",
            vec![FauxReply::json(200, "{}").with("X-SECURITY-TOKEN", "jeton-2")],
        );
        let ig = client(&server);
        ig.positions("BBBBB").await.unwrap();
        let seen = server.seen();
        let read = seen.iter().find(|call| call.path == "/positions").unwrap();
        assert_eq!(read.header("cst"), Some("cst-1"));
        assert_eq!(read.header("x-security-token"), Some("jeton-2"));
    }
}
