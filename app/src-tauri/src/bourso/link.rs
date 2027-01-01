//! The connection of BoursoBank as the application holds it: the login in progress, the session
//! that is open, and the accounts the person chose.
//!
//! Nothing is kept before the accounts are chosen: a login left half way leaves no trace. The
//! password is never kept, and never sent a second time without the person (PLAN-19 D5, D6).

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{Days, NaiveDate};
use chrono_tz::Europe::Paris;
use cookie_store::CookieStore;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::site::{Account, Home, Phone, Site, BASE, DIGITS};
use super::{Stop, StopView, SOURCE};
use crate::broker::catalogue::{BOURSOBANK, BOURSOBANK_CONNECTION};
use crate::db::{bank, connections, repo, Db};
use crate::error::{AppError, ErrorLog};
use crate::state::ConnectionState;
use crate::sync::{Emit, Event};
use crate::views::connexions::SessionFacts;

const LABEL: &str = "BoursoBank";
/// The accounts of the connection and which ones are followed.
const KEPT_KEY: &str = "bourso.comptes";
/// What a first reading asks for.
const FIRST_DAYS: u64 = 395;
/// A later one reads these days again: an operation may be booked late (D9).
const AGAIN_DAYS: u64 = 45;

/// What the vault keeps of the connection.
#[derive(Clone)]
pub struct Saved {
    pub number: String,
    /// `None` once the session is over: the number stays, so that only the password is asked.
    pub cookies: Option<CookieStore>,
}

pub trait Vault: Send + Sync {
    fn save(&self, saved: &Saved) -> Result<(), AppError>;
    fn load(&self) -> Result<Option<Saved>, AppError>;
    /// Erases every secret of the connection, and no other.
    fn clear(&self) -> Result<(), AppError>;
}

/// An account Vigie knows. Neither its name at the bank nor its IBAN is kept (D11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub followed: bool,
}

/// The accounts kept, the followed ones and the others.
pub fn kept(conn: &Connection) -> Result<Vec<Kept>, AppError> {
    let text = repo::setting_get(conn, KEPT_KEY)?;
    Ok(text
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn kind_name(kind: &str) -> String {
    match kind {
        "cav" => "Compte courant".into(),
        "livret-a" => "Livret A".into(),
        "ldd" | "ldds" => "LDDS".into(),
        "pel" => "PEL".into(),
        "cel" => "CEL".into(),
        "lep" => "LEP".into(),
        _ => "Compte d'épargne".into(),
    }
}

/// The names Vigie gives the accounts: their kind, numbered when several are alike.
fn labelled(accounts: &[Account], followed: impl Fn(&str) -> bool) -> Vec<Kept> {
    let names: Vec<String> = accounts.iter().map(|one| kind_name(&one.kind)).collect();
    accounts
        .iter()
        .enumerate()
        .map(|(at, account)| {
            let alike = |until: usize| names[..until].iter().filter(|n| **n == names[at]).count();
            let label = if alike(names.len()) > 1 {
                format!("{} {}", names[at], alike(at) + 1)
            } else {
                names[at].clone()
            };
            Kept {
                id: account.id.clone(),
                kind: account.kind.clone(),
                label,
                followed: followed(&account.id),
            }
        })
        .collect()
}

/// An account to tick or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    /// As the bank names it: shown, not kept.
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    pub followed: bool,
}

/// What a login asks for next.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum Step {
    /// The phone must confirm.
    #[serde(rename_all = "camelCase")]
    Phone {
        seconds_left: u64,
    },
    Choose {
        accounts: Vec<Choice>,
    },
    Done,
}

/// What the form and the page need to know before anything is asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    /// « ••••5678 »; absent while no number is kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub connected: bool,
    /// The accounts followed.
    pub accounts: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub pause: Duration,
    pub phone_every: Duration,
    pub phone_wait: Duration,
    /// A start without a network is tried again after this long.
    pub retry_in: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            pause: Duration::from_millis(500),
            phone_every: Duration::from_secs(3),
            phone_wait: Duration::from_secs(120),
            retry_in: Duration::from_secs(60),
        }
    }
}

/// A login that is not over.
struct Pending {
    number: String,
    site: Arc<Site>,
    phone: Option<Arc<Phone>>,
    found: Vec<Account>,
}

struct Inner {
    state: ConnectionState,
    /// The client number, once kept.
    number: Option<String>,
    live: Option<Arc<Site>>,
    pending: Option<Pending>,
}

pub struct BoursoLink {
    db: Db,
    errors: ErrorLog,
    emit: Emit,
    vault: Arc<dyn Vault>,
    base: String,
    digits: [String; 10],
    pace: Pace,
    inner: Mutex<Inner>,
    /// One login or one check of the session at a time.
    turn: tokio::sync::Mutex<()>,
    /// Raised by everything that makes the attempt in progress pointless.
    attempt: watch::Sender<u64>,
    /// Held by the reading in progress.
    reading: Arc<tokio::sync::Mutex<()>>,
    /// Raised when the reading in progress is no longer wanted.
    unwanted: watch::Sender<u64>,
}

fn today() -> NaiveDate {
    chrono::Utc::now().with_timezone(&Paris).date_naive()
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl BoursoLink {
    pub fn new(db: Db, errors: ErrorLog, emit: Emit, vault: Arc<dyn Vault>) -> Arc<Self> {
        Self::with(
            db,
            errors,
            emit,
            vault,
            BASE.to_owned(),
            DIGITS.map(str::to_owned),
            Pace::default(),
        )
    }

    /// With everything chosen: what the tests use.
    pub fn with(
        db: Db,
        errors: ErrorLog,
        emit: Emit,
        vault: Arc<dyn Vault>,
        base: String,
        digits: [String; 10],
        pace: Pace,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            errors,
            emit,
            vault,
            base,
            digits,
            pace,
            inner: Mutex::new(Inner {
                state: ConnectionState::LoggedOut,
                number: None,
                live: None,
                pending: None,
            }),
            turn: tokio::sync::Mutex::default(),
            attempt: watch::channel(0).0,
            reading: Arc::default(),
            unwanted: watch::channel(0).0,
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_state(&self, state: ConnectionState) {
        let changed = std::mem::replace(&mut self.inner().state, state) != state;
        if changed {
            (self.emit)(Event::ConnectionsChanged);
        }
    }

    pub fn facts(&self) -> SessionFacts {
        let inner = self.inner();
        SessionFacts {
            state: inner.state,
            credentials: inner.number.is_some(),
        }
    }

    pub fn is_reading(&self) -> bool {
        self.reading.try_lock().is_err()
    }

    pub fn is_alive(&self) -> bool {
        self.inner().live.is_some()
    }

    pub async fn known(&self) -> Result<Known, AppError> {
        let accounts = self.db.call(|conn| kept(conn)).await?;
        let inner = self.inner();
        Ok(Known {
            number: inner
                .number
                .as_deref()
                .map(|number| format!("••••{}", crate::secrets::key_hint(number))),
            connected: inner.live.is_some(),
            accounts: accounts
                .into_iter()
                .filter(|account| account.followed)
                .map(|account| account.label)
                .collect(),
        })
    }

    /// Makes what runs pointless, and gives what tells the next one that it is.
    fn new_attempt(&self) -> watch::Receiver<u64> {
        self.attempt.send_modify(|n| *n += 1);
        self.inner().pending = None;
        self.attempt.subscribe()
    }

    fn site(&self, cookies: Option<CookieStore>) -> Result<Arc<Site>, Stop> {
        Site::new(&self.base, self.digits.clone(), self.pace.pause, cookies).map(Arc::new)
    }

    /// A failure of the site goes to the journal; what the person did does not.
    async fn stopped(&self, stop: Stop, sent: bool) -> StopView {
        if !matches!(stop, Stop::Cancelled | Stop::Invalid(_) | Stop::Ended) {
            self.errors
                .record_error(SOURCE, "login", &stop.for_journal())
                .await;
        }
        stop.view(sent)
    }

    /// Logs in with what the person typed; without a number, with the one kept. The password is
    /// sent once, and dropped.
    pub async fn login(
        self: &Arc<Self>,
        number: Option<String>,
        password: String,
    ) -> Result<Step, StopView> {
        let typed: String = number
            .unwrap_or_default()
            .split_whitespace()
            .collect::<String>();
        let number = if typed.is_empty() {
            self.inner().number.clone()
        } else {
            Some(typed)
        };
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let refused = |why| Err(Stop::Invalid(why).view(false));
        let Some(number) = number.filter(|number| digits(number)) else {
            return refused("Le numéro client ne contient que des chiffres.");
        };
        if !digits(&password) {
            return refused("Le mot de passe ne contient que des chiffres.");
        }
        let mut stale = self.new_attempt();
        let _turn = self.turn.lock().await;
        let site = match self.site(None) {
            Ok(site) => site,
            Err(stop) => return Err(stop.view(false)),
        };
        let result = unless_stale(&mut stale, async {
            if site.sign_in(&number, &password).await? {
                let found = site.accounts().await?;
                Ok((None, found))
            } else {
                let phone = site.ask_phone(self.pace.phone_wait).await?;
                Ok((Some(Arc::new(phone)), Vec::new()))
            }
        })
        .await;
        drop(password);
        match result {
            Ok((Some(phone), _)) => {
                let seconds_left = phone.seconds_left();
                self.inner().pending = Some(Pending {
                    number,
                    site,
                    phone: Some(phone),
                    found: Vec::new(),
                });
                Ok(Step::Phone { seconds_left })
            }
            Ok((None, found)) => self.signed_in(number, site, found).await,
            Err(stop) => Err(self.stopped(stop, site.password_sent()).await),
        }
    }

    /// Waits for the phone. Answers once it confirmed, or the delay is over.
    pub async fn confirm(self: &Arc<Self>) -> Result<Step, StopView> {
        let mut stale = self.attempt.subscribe();
        let waiting = {
            let inner = self.inner();
            inner.pending.as_ref().and_then(|pending| {
                let phone = pending.phone.clone()?;
                Some((pending.number.clone(), Arc::clone(&pending.site), phone))
            })
        };
        let Some((number, site, phone)) = waiting else {
            return Err(Stop::Cancelled.view(true));
        };
        let _turn = self.turn.lock().await;
        let result = unless_stale(&mut stale, async {
            site.wait_phone(&phone, self.pace.phone_every).await?;
            site.accounts().await
        })
        .await;
        match result {
            Ok(found) => self.signed_in(number, site, found).await,
            Err(Stop::Cancelled) => Err(Stop::Cancelled.view(true)),
            Err(stop) => {
                self.inner().pending = None;
                Err(self.stopped(stop, true).await)
            }
        }
    }

    /// Leaves the login in progress. A session already open stays.
    pub fn cancel(&self) {
        drop(self.new_attempt());
    }

    /// The bank let Vigie in: the accounts are chosen, unless they already were.
    async fn signed_in(
        self: &Arc<Self>,
        number: String,
        site: Arc<Site>,
        found: Vec<Account>,
    ) -> Result<Step, StopView> {
        if found.is_empty() {
            let stop = Stop::Unsupported("Vigie n'a trouvé aucun compte bancaire chez BoursoBank.");
            return Err(self.stopped(stop, true).await);
        }
        let before = self.followed().await.map_err(|stop| stop.view(true))?;
        let same = self.inner().number.as_deref() == Some(number.as_str());
        let still: Vec<String> = found
            .iter()
            .filter(|account| before.contains(&account.id))
            .map(|account| account.id.clone())
            .collect();
        let choices = offered(&found, |id| {
            !same || still.is_empty() || before.iter().any(|known| known == id)
        });
        self.inner().pending = Some(Pending {
            number,
            site,
            phone: None,
            found,
        });
        if same && !still.is_empty() {
            self.choose(&still).await.map(|()| Step::Done)
        } else {
            Ok(Step::Choose { accounts: choices })
        }
    }

    async fn followed(&self) -> Result<Vec<String>, Stop> {
        self.db
            .call(|conn| {
                Ok(kept(conn)?
                    .into_iter()
                    .filter(|account| account.followed)
                    .map(|account| account.id)
                    .collect())
            })
            .await
            .map_err(|error| Stop::Own(error.to_string()))
    }

    /// The accounts of the session that is open, to change which ones are followed.
    pub async fn accounts(&self) -> Result<Vec<Choice>, StopView> {
        let (number, site) = {
            let inner = self.inner();
            match (inner.number.clone(), inner.live.clone()) {
                (Some(number), Some(site)) => (number, site),
                _ => return Err(Stop::Ended.view(true)),
            }
        };
        let found = match site.accounts().await {
            Ok(found) => found,
            Err(stop) => {
                if stop == Stop::Ended {
                    self.ended(&site).await;
                }
                return Err(self.stopped(stop, true).await);
            }
        };
        let before = self.followed().await.map_err(|stop| stop.view(true))?;
        let choices = offered(&found, |id| before.iter().any(|known| known == id));
        self.inner().pending = Some(Pending {
            number,
            site,
            phone: None,
            found,
        });
        Ok(choices)
    }

    /// Follows these accounts of the login in progress, keeps its session, and starts to read.
    pub async fn choose(self: &Arc<Self>, ids: &[String]) -> Result<(), StopView> {
        let (number, site, found) = {
            let inner = self.inner();
            match inner.pending.as_ref() {
                Some(pending) if pending.phone.is_none() => (
                    pending.number.clone(),
                    Arc::clone(&pending.site),
                    pending.found.clone(),
                ),
                _ => return Err(Stop::Ended.view(true)),
            }
        };
        if ids.is_empty() || ids.iter().any(|id| found.iter().all(|one| one.id != *id)) {
            return Err(Stop::Invalid("Coche au moins un compte.").view(true));
        }
        let accounts = labelled(&found, |id| ids.iter().any(|chosen| chosen == id));
        let own = |error: AppError| Stop::Own(error.to_string()).view(true);
        let reading = self.stop_reading().await;
        // The accounts of someone else are not those read before.
        let other = self
            .inner()
            .number
            .as_ref()
            .is_some_and(|known| *known != number);
        self.vault
            .save(&Saved {
                number: number.clone(),
                cookies: Some(site.cookies()),
            })
            .map_err(own)?;
        self.db
            .call(move |conn| {
                let text = serde_json::to_string(&accounts)
                    .map_err(|error| AppError::Invalid(error.to_string()))?;
                let id = BOURSOBANK_CONNECTION;
                connections::ensure(conn, id, BOURSOBANK, LABEL, "LIVE", now())?;
                if other {
                    bank::forget(conn)?;
                }
                repo::setting_set(conn, KEPT_KEY, &text)?;
                connections::mark_whole(conn, id, now())
            })
            .await
            .map_err(own)?;
        {
            let mut inner = self.inner();
            inner.pending = None;
            inner.number = Some(number);
            inner.live = Some(Arc::clone(&site));
            inner.state = ConnectionState::Connected;
        }
        (self.emit)(Event::ConnectionsChanged);
        self.read_in_background(site, reading);
        Ok(())
    }

    /// At the start of the application: opens the session again with what the vault holds. Never
    /// asks the person anything, and never logs in.
    pub async fn resume(&self) {
        let mut stale = self.attempt.subscribe();
        let saved = match self.vault.load() {
            Ok(Some(saved)) => saved,
            Ok(None) => return,
            Err(error) => {
                self.errors
                    .record_error("APP", "vault", &error.to_string())
                    .await;
                return;
            }
        };
        self.inner().number = Some(saved.number.clone());
        let site = match saved.cookies.map(|cookies| self.site(Some(cookies))) {
            Some(Ok(site)) => site,
            _ => {
                (self.emit)(Event::ConnectionsChanged);
                return;
            }
        };
        self.set_state(ConnectionState::Reconnecting);
        loop {
            match unless_stale(&mut stale, site.home()).await {
                Ok(Home::SignedIn) => {
                    self.inner().live = Some(Arc::clone(&site));
                    self.set_state(ConnectionState::Connected);
                    tracing::info!("the session of the bank is still open");
                    let reading = Arc::clone(&self.reading).lock_owned().await;
                    self.read(&site).await;
                    drop(reading);
                    (self.emit)(Event::ConnectionsChanged);
                    return;
                }
                // Logged in by the form, or logged out, meanwhile.
                Err(Stop::Cancelled) => return,
                Err(Stop::Unreachable(_)) => {
                    let wait = async {
                        tokio::time::sleep(self.pace.retry_in).await;
                        Ok(())
                    };
                    if unless_stale(&mut stale, wait).await.is_err() {
                        return;
                    }
                }
                Ok(Home::Phone | Home::SignedOut) | Err(Stop::Ended) => {
                    self.ended(&site).await;
                    return;
                }
                Err(stop) => {
                    self.set_state(ConnectionState::LoggedOut);
                    self.stopped(stop, true).await;
                    return;
                }
            }
        }
    }

    /// Reads the accounts again. `false` when no session is open.
    pub fn sync_now(self: &Arc<Self>) -> bool {
        let Some(site) = self.inner().live.clone() else {
            return false;
        };
        // One at a time: the one in progress is as good.
        if let Ok(reading) = Arc::clone(&self.reading).try_lock_owned() {
            self.read_in_background(site, reading);
        }
        true
    }

    fn read_in_background(
        self: &Arc<Self>,
        site: Arc<Site>,
        reading: tokio::sync::OwnedMutexGuard<()>,
    ) {
        let link = Arc::clone(self);
        tokio::spawn(async move {
            link.read(&site).await;
            drop(reading);
            (link.emit)(Event::ConnectionsChanged);
        });
    }

    /// Stops the reading in progress and waits for its end: nothing is written after this.
    async fn stop_reading(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.unwanted.send_modify(|n| *n += 1);
        Arc::clone(&self.reading).lock_owned().await
    }

    /// Reads the accounts followed. The caller holds `reading`.
    async fn read(&self, site: &Arc<Site>) {
        let mut unwanted = self.unwanted.subscribe();
        if !self.is_live(site) {
            return;
        }
        let result = unless_stale(&mut unwanted, self.read_all(site)).await;
        let stored = match result {
            // Every account was read: what is kept changes now, all at once (D7).
            Ok(readings) => self.store(readings).await,
            Err(stop) => Err(stop),
        };
        match stored {
            Ok(()) => self.still_open(site).await,
            Err(Stop::Ended) => self.ended(site).await,
            Err(Stop::Cancelled) => {}
            Err(stop) => {
                self.errors
                    .record_error(SOURCE, "operations", &stop.for_journal())
                    .await;
            }
        }
    }

    async fn read_all(&self, site: &Site) -> Result<Vec<bank::Reading>, Stop> {
        if site.home().await? != Home::SignedIn {
            return Err(Stop::Ended);
        }
        let today = today();
        let wanted = self
            .db
            .call(|conn| {
                kept(conn)?
                    .into_iter()
                    .filter(|account| account.followed)
                    .map(|account| Ok((bank::last_day(conn, &account.id)?, account.id)))
                    .collect::<Result<Vec<_>, AppError>>()
            })
            .await
            .map_err(|error| Stop::Own(error.to_string()))?;
        let shown = site.accounts().await?;
        let mut readings = Vec::new();
        for (last, id) in wanted {
            let account = shown
                .iter()
                .find(|account| account.id == id)
                .ok_or(Stop::Unsupported(
                "un compte suivi n'est plus affiché par BoursoBank, choisis tes comptes à nouveau",
            ))?;
            let balance = account.balance.ok_or(Stop::Changed("le solde"))?;
            // From the last reading, however old: nothing is missed in between.
            let first = today - Days::new(FIRST_DAYS);
            let from = last.map_or(first, |last| first.max(last - Days::new(AGAIN_DAYS)));
            readings.push(bank::Reading {
                account: id,
                balance,
                from,
                operations: site.operations(account, from, today).await?,
            });
        }
        Ok(readings)
    }

    async fn store(&self, readings: Vec<bank::Reading>) -> Result<(), Stop> {
        let changes = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                let changes = readings
                    .iter()
                    .map(|reading| bank::store(&tx, reading, today(), now()))
                    .collect::<Result<Vec<_>, _>>()?;
                connections::mark_synced(&tx, BOURSOBANK_CONNECTION, now())?;
                tx.commit()?;
                Ok(changes)
            })
            .await
            .map_err(|error| Stop::Own(error.to_string()))?;
        for change in changes {
            // Counts and yes or no: no label, no amount (D3).
            tracing::info!(?change, "a bank account was read");
        }
        Ok(())
    }

    fn is_live(&self, site: &Arc<Site>) -> bool {
        self.inner()
            .live
            .as_ref()
            .is_some_and(|live| Arc::ptr_eq(live, site))
    }

    /// Whether no other session took the place of `site`.
    fn is_mine(&self, site: &Arc<Site>) -> bool {
        self.inner()
            .live
            .as_ref()
            .is_none_or(|live| Arc::ptr_eq(live, site))
    }

    /// The session answered: what the site changed of it is kept, and past failures are over.
    async fn still_open(&self, site: &Arc<Site>) {
        let mine = self.is_live(site);
        let number = self.inner().number.clone().filter(|_| mine);
        let Some(number) = number else { return };
        let saved = self.vault.save(&Saved {
            number,
            cookies: Some(site.cookies()),
        });
        if let Err(error) = saved {
            self.errors
                .record_error("APP", "vault", &error.to_string())
                .await;
        }
        let _ = self
            .db
            .call(|conn| connections::mark_whole(conn, BOURSOBANK_CONNECTION, now()))
            .await;
    }

    /// The session is over: it is erased, the number stays.
    async fn ended(&self, site: &Arc<Site>) {
        if !self.is_mine(site) {
            return;
        }
        let number = {
            let mut inner = self.inner();
            inner.live = None;
            inner.number.clone()
        };
        tracing::info!("the session of the bank is over");
        if let Some(number) = number {
            let saved = self.vault.save(&Saved {
                number,
                cookies: None,
            });
            if let Err(error) = saved {
                self.errors
                    .record_error("APP", "vault", &error.to_string())
                    .await;
            }
        }
        self.set_state(ConnectionState::LoggedOut);
    }

    /// Forgets the connection: its session, its number, the accounts chosen and everything read of
    /// them (D10).
    pub async fn logout(&self) -> Result<(), AppError> {
        drop(self.new_attempt());
        let _reading = self.stop_reading().await;
        {
            let mut inner = self.inner();
            inner.live = None;
            inner.number = None;
            inner.state = ConnectionState::LoggedOut;
        }
        let cleared = self.vault.clear();
        let forgotten = self
            .db
            .call(|conn| {
                let tx = conn.transaction()?;
                tx.execute("DELETE FROM settings WHERE key = ?1", [KEPT_KEY])?;
                bank::forget(&tx)?;
                tx.execute(
                    "UPDATE connections SET last_sync_at = NULL, data_as_of = NULL WHERE id = ?1",
                    [BOURSOBANK_CONNECTION],
                )?;
                tx.commit()?;
                Ok(())
            })
            .await;
        (self.emit)(Event::ConnectionsChanged);
        cleared.and(forgotten)
    }
}

fn offered(found: &[Account], followed: impl Fn(&str) -> bool) -> Vec<Choice> {
    labelled(found, followed)
        .into_iter()
        .zip(found)
        .map(|(kept, account)| Choice {
            id: kept.id,
            name: if account.name.is_empty() {
                kept.label
            } else {
                account.name.clone()
            },
            kind: kind_name(&kept.kind),
            balance: account.balance,
            followed: kept.followed,
        })
        .collect()
}

/// Runs `work` until it ends, or another attempt makes it pointless.
async fn unless_stale<T>(
    stale: &mut watch::Receiver<u64>,
    work: impl Future<Output = Result<T, Stop>>,
) -> Result<T, Stop> {
    tokio::select! {
        biased;
        _ = stale.changed() => Err(Stop::Cancelled),
        result = work => result,
    }
}

#[cfg(test)]
mod tests;
