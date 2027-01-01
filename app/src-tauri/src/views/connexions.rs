//! The connections, read by the screen of the connections and the top bar (PLAN-8 D3 to D6).
//!
//! Everything the screen says of a connection is worked out here: its state, the date of its
//! data, its value and what it can do. The screen never asks whether a broker is connected.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::Serialize;
use tauri::State;

use crate::broker::catalogue::{self, Entry as BrokerEntry};
use crate::broker::trade_republic::INSTRUMENT_TOPICS;
use crate::broker::{AccessKind, Capabilities, Connector};
use crate::commands::read_entries;
use crate::db::leverage::{self, LevAccount, LevBalance};
use crate::db::{connections, repo, Db};
use crate::domain::leverage as figures;
use crate::error::AppError;
use crate::state::{AppState, ConnectionState};
use crate::sync::PriceBoard;
use crate::views::insurance;
use crate::views::panne::{self, Failure};

/// A failure this recent makes a connection fail (PLAN-8 D3): ten minutes.
const RECENT_SECS: i64 = 10 * 60;
const DISCREET_KEY: &str = "ui.discret";

/// The state of a connection: a closed list, the same everywhere the screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionStatus {
    /// Nothing saved, no account, never read: the connection has no card.
    NotSetUp,
    UpToDate,
    Connecting,
    /// The broker waits for a confirmation or a code (see [`Action`]).
    ActionNeeded,
    /// Connected, but its source failed in the last ten minutes.
    Failing,
    /// Not connected, but set up: identifiers, accounts or a past synchronisation.
    Disconnected,
}

impl ConnectionStatus {
    /// Whether the connection needs a look from the user.
    pub fn to_review(self) -> bool {
        matches!(
            self,
            Self::ActionNeeded | Self::Failing | Self::Disconnected
        )
    }
}

/// What an `ActionNeeded` connection waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Code,
    Confirmation,
}

/// What the session of a connection says. Only a connection with a live session has one.
#[derive(Debug, Clone, Copy)]
pub struct SessionFacts {
    pub state: ConnectionState,
    /// Whether identifiers or a session are saved in the vault.
    pub credentials: bool,
}

/// The state of a connection from what is known of it (PLAN-8 D3). `has_data`: an account is
/// attached, or it was read once. `failing`: its source failed recently.
pub fn status_of(session: Option<SessionFacts>, has_data: bool, failing: bool) -> ConnectionStatus {
    let (state, credentials) = session.map_or((ConnectionState::LoggedOut, false), |facts| {
        (facts.state, facts.credentials)
    });
    match state {
        ConnectionState::Connected if failing => ConnectionStatus::Failing,
        ConnectionState::Connected => ConnectionStatus::UpToDate,
        ConnectionState::Reconnecting => ConnectionStatus::Connecting,
        ConnectionState::WaitingConfirmation | ConnectionState::NeedsAuthenticatorCode => {
            ConnectionStatus::ActionNeeded
        }
        ConnectionState::LoggedOut if credentials || has_data => ConnectionStatus::Disconnected,
        ConnectionState::LoggedOut => ConnectionStatus::NotSetUp,
    }
}

/// A quantity gap is listed but says nothing of a service that stopped answering. Neither does
/// a question about one instrument that the broker does not list.
fn service_failed(source: &str, topic: &str) -> bool {
    match source {
        "APP" => topic != "positions" && topic != crate::sync::leverage::DATA_TOPIC,
        "TRADE_REPUBLIC" => !INSTRUMENT_TOPICS.contains(&topic),
        _ => true,
    }
}

#[cfg(test)]
pub(crate) fn service_failed_for_tests(source: &str, topic: &str) -> bool {
    service_failed(source, topic)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub id: String,
    /// Code of the catalogue.
    pub broker: String,
    /// Name of the broker, from the catalogue.
    pub broker_name: String,
    pub country: String,
    pub label: String,
    pub environment: String,
    pub colour: String,
    pub capabilities: Capabilities,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_as_of: Option<i64>,
    pub status: ConnectionStatus,
    /// What the connection waits for, when its status is `ACTION_NEEDED`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// What went wrong lately, and what to do about it. Absent once everything was read again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// When everything was last read without a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole_at: Option<i64>,
    /// The accounts attached: « PEA », « CTO », « Crypto ».
    pub accounts: Vec<String>,
    /// What its accounts are worth; absent in discreet mode, and for a connection without account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// The value counts a last close, not a price now.
    pub value_is_close: bool,
    /// For a leveraged connection: the gains and losses in progress, a part of its value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running_gain: Option<f64>,
}

/// A service that is not a broker and failed lately.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceFailure {
    pub name: &'static str,
    pub affects: &'static str,
    /// Unix seconds, of its latest failure.
    pub at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsView {
    /// The connections that are set up, in the order they were created.
    pub connections: Vec<ConnectionView>,
    /// Whether a source of prices in real time answers (PLAN-8 D5).
    pub market_live: bool,
    /// How many connections have a state to look at.
    pub to_review: usize,
    /// A service that is not a connection failed in the last ten minutes.
    pub service_failing: bool,
    /// Which ones, the latest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<ServiceFailure>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueEntryView {
    pub code: String,
    pub name: String,
    pub country: String,
    pub colour: String,
    pub capabilities: Capabilities,
    /// False when a connection of this broker already exists (PLAN-8 D8).
    pub available: bool,
}

#[tauri::command]
pub async fn connections_list(state: State<'_, AppState>) -> Result<ConnectionsView, AppError> {
    connections_at(
        &state.db,
        &state.prices,
        &state.sessions(),
        state.market_live(),
        Utc::now().timestamp(),
    )
    .await
}

#[tauri::command]
pub async fn catalogue_list(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogueEntryView>, AppError> {
    catalogue_at(&state.db, &state.sessions(), Utc::now().timestamp()).await
}

#[tauri::command]
pub async fn connection_sync(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.sync_now(&id)
}

/// Opens the session again with the identifiers saved. Fails when there are none.
#[tauri::command]
pub async fn connection_reconnect(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.reconnect(&id)
}

#[tauri::command]
pub async fn connections_sync_all(state: State<'_, AppState>) -> Result<(), AppError> {
    state.sync_all_now()
}

/// What is read in the database for the connections, in one call.
struct Read {
    rows: Vec<connections::ConnectionRow>,
    entries: Vec<crate::commands::Entry>,
    accounts: Vec<(String, String)>,
    /// The accounts of the leveraged brokers, with their latest figures (PLAN-9).
    leveraged: Vec<(LevAccount, Option<LevBalance>)>,
    /// What the contracts of insurance of a connection are worth (PLAN-14).
    insured: HashMap<String, f64>,
    /// The bank accounts followed (PLAN-19), all of the connection of the bank.
    banked: Vec<String>,
    /// The sum of their balances; absent before the first reading.
    bank_balance: Option<f64>,
    /// Newest first.
    failures: Vec<repo::AppErrorRow>,
    /// When each connection was last read whole.
    whole: HashMap<String, i64>,
    discreet: bool,
}

/// The label of an account kind on a card.
fn account_label(kind: &str) -> String {
    match kind {
        "PEA" | "CTO" => kind.to_owned(),
        "CRYPTO" => "Crypto".to_owned(),
        "SPREADBET" => "Spread betting".to_owned(),
        "INSURANCE" => "Assurance vie".to_owned(),
        other => other.to_owned(),
    }
}

/// The order the accounts are listed in: « PEA · CTO · Crypto ».
fn account_rank(kind: &str) -> u8 {
    match kind {
        "PEA" => 0,
        "CTO" => 1,
        "CRYPTO" => 2,
        _ => 3,
    }
}

/// A connection whose broker the catalogue does not know is left out: it was written by a
/// later version, and nothing could read it. So is one that is not set up (D6).
pub(crate) async fn connections_at(
    db: &Db,
    prices: &PriceBoard,
    sessions: &HashMap<String, SessionFacts>,
    market_live: bool,
    now: i64,
) -> Result<ConnectionsView, AppError> {
    let read = db
        .call(move |conn| {
            let rows = connections::list(conn)?;
            let mut leveraged = Vec::new();
            for row in &rows {
                for account in leverage::accounts_of(conn, &row.id)? {
                    let latest = leverage::latest_balance(conn, &account.id)?;
                    leveraged.push((account, latest));
                }
            }
            let mut insured = HashMap::new();
            for row in &rows {
                if let Some(view) = insurance::insurance_of(conn, &row.id)? {
                    insured.insert(row.id.clone(), view.value);
                }
            }
            let mut whole = HashMap::new();
            for row in &rows {
                if let Some(at) = connections::whole_at(conn, &row.id)? {
                    whole.insert(row.id.clone(), at);
                }
            }
            Ok(Read {
                rows,
                whole,
                leveraged,
                insured,
                bank_balance: super::banque::balance(conn)?,
                banked: crate::bourso::link::kept(conn)?
                    .into_iter()
                    .filter(|account| account.followed)
                    .map(|account| account.label)
                    .collect(),
                entries: read_entries(conn, &repo::Whose::Every)?,
                accounts: repo::account_kinds_by_connection(conn)?,
                failures: repo::app_errors_since(conn, now - RECENT_SECS)?,
                discreet: repo::setting_get(conn, DISCREET_KEY)?.as_deref() == Some("1"),
            })
        })
        .await?;

    let mut kinds: HashMap<&str, Vec<&str>> = HashMap::new();
    for (connection, kind) in &read.accounts {
        kinds.entry(connection).or_default().push(kind);
    }
    let mut views = Vec::new();
    for row in &read.rows {
        let Some(entry) = catalogue::find(&row.broker) else {
            continue;
        };
        let Some(connector) = Connector::of_broker(&row.broker) else {
            continue;
        };
        let mine = kinds.get(row.id.as_str());
        let leveraged: Vec<&(LevAccount, Option<LevBalance>)> = read
            .leveraged
            .iter()
            .filter(|(account, _)| account.connection_id == row.id)
            .collect();
        let session = sessions.get(&row.id).copied();
        let whole_at = read.whole.get(&row.id).copied();
        // Once everything was read again, what failed before is over. And who disconnected on
        // purpose, which erases the identifiers, has nothing to be told.
        let failure = read
            .failures
            .iter()
            .find(|error| {
                error.source == entry.error_source
                    && service_failed(&error.source, &error.topic)
                    && whole_at.is_none_or(|at| error.ts > at)
            })
            .filter(|_| session.is_some_and(|facts| facts.credentials))
            .map(|error| panne::explain(entry.name, error));
        let insured = read.insured.get(&row.id).copied();
        let has_data = mine.is_some()
            || !leveraged.is_empty()
            || insured.is_some()
            || row.last_sync_at.is_some();
        // A file has no session: what was read from it is there, and says its date.
        let from_file = connector.capabilities().access == AccessKind::FileImport;
        let status = if from_file && has_data {
            ConnectionStatus::UpToDate
        } else {
            status_of(session, has_data, failure.is_some())
        };
        if status == ConnectionStatus::NotSetUp {
            continue;
        }
        let mut labels: Vec<&str> = mine.cloned().unwrap_or_default();
        labels.extend(leveraged.iter().map(|(account, _)| account.kind.as_str()));
        labels.extend(insured.map(|_| "INSURANCE"));
        labels.sort_by_key(|kind| account_rank(kind));
        let mut accounts: Vec<String> = Vec::new();
        for kind in labels {
            let label = account_label(kind);
            if !accounts.contains(&label) {
                accounts.push(label);
            }
        }
        if row.broker == catalogue::BOURSOBANK {
            accounts.extend(read.banked.iter().cloned());
        }
        let held: Vec<&crate::commands::Entry> = read
            .entries
            .iter()
            .filter(|held| held.connection_id == row.id)
            .collect();
        let (capital, running_gain) = match figures_of(&leveraged) {
            Some((capital, gain)) if !read.discreet => (Some(capital), Some(gain)),
            _ => (None, None),
        };
        let value = if !leveraged.is_empty() {
            capital
        } else if row.broker == catalogue::BOURSOBANK {
            read.bank_balance.filter(|_| !read.discreet)
        } else if insured.is_some() {
            insured.filter(|_| !read.discreet)
        } else {
            (mine.is_some() && !read.discreet)
                .then(|| held.iter().map(|held| held.value(prices)).sum::<f64>())
        };
        let value_is_close = held
            .iter()
            .filter(|held| held.qty > 0.0)
            .any(|held| held.price(prices).is_none_or(|(_, is_close)| is_close));
        views.push(ConnectionView {
            colour: row
                .colour
                .clone()
                .unwrap_or_else(|| entry.colour.to_owned()),
            capabilities: connector.capabilities(),
            id: row.id.clone(),
            broker: row.broker.clone(),
            broker_name: entry.name.to_owned(),
            country: entry.country.to_owned(),
            label: row.label.clone(),
            environment: row.environment.clone(),
            last_sync_at: row.last_sync_at,
            data_as_of: row.data_as_of,
            status,
            action: action_of(session),
            failure,
            whole_at,
            accounts,
            value,
            value_is_close,
            running_gain,
        });
    }
    let to_review = views.iter().filter(|view| view.status.to_review()).count();
    let mut services: Vec<ServiceFailure> = Vec::new();
    for error in &read.failures {
        if catalogue::is_broker_source(&error.source)
            || !service_failed(&error.source, &error.topic)
        {
            continue;
        }
        let (name, affects) = panne::service(&error.source);
        if services.iter().all(|seen| seen.name != name) {
            services.push(ServiceFailure {
                name,
                affects,
                at: error.ts,
            });
        }
    }
    Ok(ConnectionsView {
        connections: views,
        market_live,
        to_review,
        service_failing: !services.is_empty(),
        services,
    })
}

/// What the leveraged accounts of a connection are worth: their capital (PLAN-9 D5), never the
/// exposure of their positions, and the gains in progress that are a part of it. Only when they
/// are all in euros and all read: Vigie does not add currencies here, and a sum with an account
/// missing would be wrong. `None` for a connection without such an account.
fn figures_of(accounts: &[&(LevAccount, Option<LevBalance>)]) -> Option<(f64, f64)> {
    if accounts.is_empty() {
        return None;
    }
    let mut capital = 0.0;
    let mut gain = 0.0;
    for (account, balance) in accounts {
        let balance = balance.as_ref().filter(|_| account.currency == "EUR")?;
        capital += figures::capital(balance.balance, balance.profit_loss);
        gain += balance.profit_loss;
    }
    Some((capital, gain))
}

fn action_of(session: Option<SessionFacts>) -> Option<Action> {
    match session?.state {
        ConnectionState::NeedsAuthenticatorCode => Some(Action::Code),
        ConnectionState::WaitingConfirmation => Some(Action::Confirmation),
        _ => None,
    }
}

/// The catalogue, with what each broker can do and whether it can still be added.
pub(crate) async fn catalogue_at(
    db: &Db,
    sessions: &HashMap<String, SessionFacts>,
    now: i64,
) -> Result<Vec<CatalogueEntryView>, AppError> {
    // A connection that is not set up has no card, so it does not hold its broker (D6, D8).
    let view = connections_at(db, &PriceBoard::default(), sessions, false, now).await?;
    let configured: HashSet<&str> = view
        .connections
        .iter()
        .map(|card| card.broker.as_str())
        .collect();
    Ok(catalogue::CATALOGUE
        .iter()
        .filter_map(|entry| Some((entry, Connector::of_broker(entry.code)?)))
        .map(
            |(entry, connector): (&BrokerEntry, Connector)| CatalogueEntryView {
                code: entry.code.to_owned(),
                name: entry.name.to_owned(),
                country: entry.country.to_owned(),
                colour: entry.colour.to_owned(),
                capabilities: connector.capabilities(),
                available: !configured.contains(entry.code),
            },
        )
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ConnectionState as S;

    const NOW: i64 = 1_797_339_600;

    fn facts(state: S, credentials: bool) -> Option<SessionFacts> {
        Some(SessionFacts { state, credentials })
    }

    #[test]
    fn works_out_the_state_of_a_connection_from_every_combination() {
        use ConnectionStatus::*;
        let states = [
            S::LoggedOut,
            S::WaitingConfirmation,
            S::NeedsAuthenticatorCode,
            S::Connected,
            S::Reconnecting,
        ];
        for state in states {
            for credentials in [false, true] {
                for has_data in [false, true] {
                    for failing in [false, true] {
                        let expected = match state {
                            S::Connected if failing => Failing,
                            S::Connected => UpToDate,
                            S::Reconnecting => Connecting,
                            S::WaitingConfirmation | S::NeedsAuthenticatorCode => ActionNeeded,
                            S::LoggedOut if credentials || has_data => Disconnected,
                            S::LoggedOut => NotSetUp,
                        };
                        assert_eq!(
                            status_of(facts(state, credentials), has_data, failing),
                            expected,
                            "{state:?} credentials={credentials} data={has_data} failing={failing}"
                        );
                    }
                }
            }
        }
        // A connection without a session is never connected.
        assert_eq!(status_of(None, false, false), NotSetUp);
        assert_eq!(status_of(None, true, true), Disconnected);
    }

    #[test]
    fn counts_the_states_to_look_at_and_only_them() {
        use ConnectionStatus::*;
        let to_review: Vec<_> = [
            NotSetUp,
            UpToDate,
            Connecting,
            ActionNeeded,
            Failing,
            Disconnected,
        ]
        .into_iter()
        .filter(|status| status.to_review())
        .collect();
        assert_eq!(to_review, [ActionNeeded, Failing, Disconnected]);
    }

    #[test]
    fn writes_the_states_the_way_the_screen_reads_them() {
        let json = serde_json::to_value([
            ConnectionStatus::NotSetUp,
            ConnectionStatus::UpToDate,
            ConnectionStatus::ActionNeeded,
        ])
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!(["NOT_SET_UP", "UP_TO_DATE", "ACTION_NEEDED"])
        );
    }

    async fn insert_error(db: &Db, ts: i64, source: &'static str, topic: &'static str) {
        db.call(move |conn| repo::app_error_insert(conn, ts, source, topic, "message"))
            .await
            .unwrap();
    }

    async fn view(db: &Db, sessions: &HashMap<String, SessionFacts>) -> ConnectionsView {
        connections_at(db, &PriceBoard::default(), sessions, false, NOW)
            .await
            .unwrap()
    }

    fn only(state: S, credentials: bool) -> HashMap<String, SessionFacts> {
        HashMap::from([("tr".to_owned(), SessionFacts { state, credentials })])
    }

    #[tokio::test]
    async fn a_new_base_has_no_card_and_trade_republic_can_be_added() {
        let db = Db::open_in_memory().unwrap();
        let view = view(&db, &only(S::LoggedOut, false)).await;
        assert!(view.connections.is_empty());
        assert_eq!(view.to_review, 0);
        assert!(!view.market_live);
        let catalogue = catalogue_at(&db, &only(S::LoggedOut, false), NOW)
            .await
            .unwrap();
        let tr = catalogue
            .iter()
            .find(|e| e.code == "TRADE_REPUBLIC")
            .unwrap();
        assert!(tr.available);
        assert_eq!(tr.colour, "#c3cad5");
    }

    #[tokio::test]
    async fn lists_the_connection_of_trade_republic_with_what_it_can_do() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::mark_synced(conn, "tr", NOW - 3600))
            .await
            .unwrap();
        let view = view(&db, &only(S::LoggedOut, true)).await;
        assert_eq!(view.connections.len(), 1);
        let card = &view.connections[0];
        assert_eq!(card.id, "tr");
        assert_eq!(card.broker, "TRADE_REPUBLIC");
        assert_eq!(card.broker_name, "Trade Republic");
        assert_eq!(card.environment, "LIVE");
        assert_eq!(card.colour, "#c3cad5");
        assert_eq!(card.status, ConnectionStatus::Disconnected);
        assert_eq!(card.data_as_of, Some(NOW - 3600));
        assert_eq!(card.capabilities, catalogue::TRADE_REPUBLIC_CAPABILITIES);
        assert_eq!(view.to_review, 1);
        let json = serde_json::to_value(card).unwrap();
        assert_eq!(json["capabilities"]["access"], "UNOFFICIAL");
        assert_eq!(json["capabilities"]["livePrices"], true);
        assert_eq!(json["brokerName"], "Trade Republic");
        assert_eq!(json["status"], "DISCONNECTED");
        assert!(json.get("action").is_none());
    }

    #[tokio::test]
    async fn no_card_is_kept_for_a_connection_of_a_broker_unknown_here() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment, last_sync_at)
                 VALUES('x', 'COURTIER_FUTUR', 'Futur', 'LIVE', 1)",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let view = view(&db, &only(S::LoggedOut, false)).await;
        assert!(view.connections.is_empty());
    }

    #[tokio::test]
    async fn a_failure_of_its_own_source_fails_a_connection_for_ten_minutes_only() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::mark_synced(conn, "tr", NOW - 60))
            .await
            .unwrap();
        let connected = only(S::Connected, true);
        assert_eq!(
            view(&db, &connected).await.connections[0].status,
            ConnectionStatus::UpToDate
        );
        // A quantity gap, and a failure of another service, do not fail Trade Republic.
        insert_error(&db, NOW - 10, "APP", "positions").await;
        insert_error(&db, NOW - 10, "YAHOO", "chart").await;
        let seen = view(&db, &connected).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::UpToDate);
        assert!(seen.service_failing, "Yahoo is a service that failed");
        let named: Vec<&str> = seen.services.iter().map(|service| service.name).collect();
        assert_eq!(named, ["Yahoo"]);
        // An old failure of its own source does not either; a recent one does.
        insert_error(&db, NOW - 601, "TRADE_REPUBLIC", "export").await;
        assert_eq!(
            view(&db, &connected).await.connections[0].status,
            ConnectionStatus::UpToDate
        );
        insert_error(&db, NOW - 599, "TRADE_REPUBLIC", "export").await;
        let seen = view(&db, &connected).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::Failing);
        assert_eq!(seen.to_review, 1);
        // Not connected, the failure changes nothing.
        let off = view(&db, &only(S::LoggedOut, true)).await;
        assert_eq!(off.connections[0].status, ConnectionStatus::Disconnected);
    }

    #[tokio::test]
    async fn an_instrument_the_broker_does_not_list_does_not_fail_the_connection() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::mark_synced(conn, "tr", NOW - 60))
            .await
            .unwrap();
        insert_error(&db, NOW - 10, "TRADE_REPUBLIC", "aggregateHistoryLight").await;
        insert_error(&db, NOW - 10, "TRADE_REPUBLIC", "instrument").await;
        let seen = view(&db, &only(S::Connected, true)).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::UpToDate);
        assert!(seen.connections[0].failure.is_none());
        assert!(!seen.service_failing);
    }

    #[tokio::test]
    async fn a_failure_is_explained_until_everything_is_read_again() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::mark_synced(conn, "tr", NOW - 60))
            .await
            .unwrap();
        let connected = only(S::Connected, true);
        insert_error(&db, NOW - 20, "TRADE_REPUBLIC", "export").await;
        let seen = view(&db, &connected).await;
        let failure = seen.connections[0].failure.as_ref().unwrap();
        assert_eq!(failure.at, NOW - 20);
        assert!(failure.reason.contains("tes opérations"));
        // One part read again is not enough; the whole is.
        db.call(|conn| connections::mark_synced(conn, "tr", NOW - 10))
            .await
            .unwrap();
        let seen = view(&db, &connected).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::Failing);
        db.call(|conn| connections::mark_whole(conn, "tr", NOW - 10))
            .await
            .unwrap();
        let seen = view(&db, &connected).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::UpToDate);
        assert!(seen.connections[0].failure.is_none());
        assert_eq!(seen.connections[0].whole_at, Some(NOW - 10));
        // A later failure counts again.
        insert_error(&db, NOW - 5, "TRADE_REPUBLIC", "export").await;
        let seen = view(&db, &connected).await;
        assert_eq!(seen.connections[0].status, ConnectionStatus::Failing);
    }

    #[tokio::test]
    async fn only_the_quantity_gaps_leave_the_services_unaccused() {
        let db = Db::open_in_memory().unwrap();
        insert_error(&db, NOW - 10, "APP", "positions").await;
        let seen = view(&db, &only(S::Connected, true)).await;
        assert!(!seen.service_failing);
        insert_error(&db, NOW - 10, "APP", "accountPairs").await;
        assert!(view(&db, &only(S::Connected, true)).await.service_failing);
    }

    #[tokio::test]
    async fn says_what_the_connection_waits_for() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::mark_synced(conn, "tr", NOW))
            .await
            .unwrap();
        for (state, action) in [
            (S::NeedsAuthenticatorCode, Some(Action::Code)),
            (S::WaitingConfirmation, Some(Action::Confirmation)),
            (S::Reconnecting, None),
        ] {
            let seen = view(&db, &only(state, true)).await;
            assert_eq!(seen.connections[0].action, action);
        }
    }

    #[tokio::test]
    async fn the_available_brokers_are_those_without_a_connection_set_up() {
        let db = Db::open_in_memory().unwrap();
        let state = |list: &[CatalogueEntryView], code: &str| {
            list.iter().find(|e| e.code == code).unwrap().available
        };
        let off = only(S::LoggedOut, false);
        // The row of `tr` exists in every base, but it is not set up: it holds nothing.
        let before = catalogue_at(&db, &off, NOW).await.unwrap();
        assert!(before.iter().all(|entry| entry.available));
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment, last_sync_at)
                 VALUES('autre', ?1, 'Fictif', 'DEMO', 1)",
                [crate::broker::fictif::FICTIF],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let after = catalogue_at(&db, &off, NOW).await.unwrap();
        assert!(state(&after, "TRADE_REPUBLIC"));
        assert!(!state(&after, crate::broker::fictif::FICTIF));
        // Identifiers saved make Trade Republic set up, and no longer available.
        let saved = catalogue_at(&db, &only(S::LoggedOut, true), NOW)
            .await
            .unwrap();
        assert!(!state(&saved, "TRADE_REPUBLIC"));
    }

    /// A base with the connection of IG and one account, read at `balance`, `profit_loss`.
    async fn with_ig(db: &Db, currency: &'static str, read: bool) {
        db.call(move |conn| {
            crate::db::connections::ensure(conn, "ig", "IG", "IG", "DEMO", 1)?;
            leverage::upsert_account(
                conn,
                &LevAccount {
                    id: "ig:AAAAA".into(),
                    connection_id: "ig".into(),
                    external_id: "AAAAA".into(),
                    kind: "SPREADBET".into(),
                    label: "Spread bet".into(),
                    currency: currency.into(),
                },
            )?;
            if read {
                leverage::add_balance(
                    conn,
                    &LevBalance {
                        account_id: "ig:AAAAA".into(),
                        as_of: 1,
                        balance: 10_000.0,
                        deposit: 1_250.5,
                        profit_loss: -180.25,
                        available: 8_569.25,
                    },
                )?;
            }
            crate::db::connections::mark_synced(conn, "ig", NOW - 60)
        })
        .await
        .unwrap();
    }

    fn sessions_with_ig(state: S) -> HashMap<String, SessionFacts> {
        let mut sessions = only(S::LoggedOut, false);
        sessions.insert(
            "ig".to_owned(),
            SessionFacts {
                state,
                credentials: true,
            },
        );
        sessions
    }

    #[tokio::test]
    async fn the_card_of_a_leveraged_connection_shows_its_capital_and_not_its_exposure() {
        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "EUR", true).await;
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        let card = list
            .connections
            .iter()
            .find(|card| card.id == "ig")
            .unwrap();
        assert_eq!(card.broker, "IG");
        assert_eq!(card.status, ConnectionStatus::UpToDate);
        assert_eq!(card.accounts, ["Spread betting"]);
        assert_eq!(card.environment, "DEMO");
        assert_eq!(
            card.capabilities.families,
            [crate::broker::Family::Leveraged]
        );
        assert!(!card.capabilities.live_prices);
        // The funds plus the running gains: 10 000 - 180.25. The margin is not added.
        assert_eq!(card.value, Some(9_819.75));
        // The gains in progress are a part of that capital, told apart.
        assert_eq!(card.running_gain, Some(-180.25));
        assert!(!card.value_is_close);
        // Trade Republic is not set up: only one card.
        assert_eq!(list.connections.len(), 1);
    }

    #[tokio::test]
    async fn a_leveraged_connection_without_euros_or_without_a_read_has_no_value() {
        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "USD", true).await;
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        // Currencies are not added here: no sum rather than a wrong one.
        assert_eq!(list.connections[0].value, None);
        assert_eq!(list.connections[0].running_gain, None);

        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "EUR", false).await;
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        assert_eq!(list.connections[0].value, None);
    }

    #[tokio::test]
    async fn the_discreet_mode_hides_the_capital_and_the_gains_of_a_leveraged_card() {
        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "EUR", true).await;
        db.call(|conn| repo::setting_set(conn, DISCREET_KEY, "1"))
            .await
            .unwrap();
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        let card = &list.connections[0];
        assert_eq!((card.value, card.running_gain), (None, None));
        // The card is still there, with its accounts and its state.
        assert_eq!(card.accounts, ["Spread betting"]);
        assert_eq!(card.status, ConnectionStatus::UpToDate);
    }

    #[tokio::test]
    async fn a_disconnected_leveraged_connection_keeps_its_card_and_its_data() {
        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "EUR", true).await;
        let mut off = sessions_with_ig(S::LoggedOut);
        off.get_mut("ig").unwrap().credentials = false;
        let list = view(&db, &off).await;
        let card = &list.connections[0];
        assert_eq!(card.status, ConnectionStatus::Disconnected);
        assert_eq!(card.value, Some(9_819.75));
        assert_eq!(card.data_as_of, Some(NOW - 60));
        assert_eq!(list.to_review, 1);
        // IG is no longer offered: it already has its card.
        let catalogue = catalogue_at(&db, &off, NOW).await.unwrap();
        assert!(!catalogue.iter().find(|e| e.code == "IG").unwrap().available);
    }

    #[tokio::test]
    async fn a_failure_of_ig_fails_its_card_but_a_note_on_its_data_does_not() {
        let db = Db::open_in_memory().unwrap();
        with_ig(&db, "EUR", true).await;
        insert_error(&db, NOW - 30, "APP", crate::sync::leverage::DATA_TOPIC).await;
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        assert_eq!(list.connections[0].status, ConnectionStatus::UpToDate);
        assert!(!list.service_failing);
        insert_error(&db, NOW - 30, "IG", "positions").await;
        let list = view(&db, &sessions_with_ig(S::Connected)).await;
        assert_eq!(list.connections[0].status, ConnectionStatus::Failing);
        // It says nothing of the services that are not a broker.
        assert!(!list.service_failing);
    }

    #[test]
    fn a_closed_list_of_account_labels() {
        assert_eq!(account_label("PEA"), "PEA");
        assert_eq!(account_label("CTO"), "CTO");
        assert_eq!(account_label("CRYPTO"), "Crypto");
        assert_eq!(account_label("SPREADBET"), "Spread betting");
        assert_eq!(account_label("CFD"), "CFD");
        assert!(account_rank("CRYPTO") < account_rank("CFD"));
        assert!(account_rank("PEA") < account_rank("CTO"));
        assert!(account_rank("CTO") < account_rank("CRYPTO"));
    }
}
