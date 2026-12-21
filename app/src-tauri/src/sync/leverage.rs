//! The synchronisation of a leveraged connection (PLAN-9, lot 99): reads its accounts, positions
//! and operations through the connector and copies them into the tables of version 10.
//!
//! One transaction per account: a read that fails leaves what was there, and the other accounts
//! are read all the same. The calls go through the budget of the client (ten a minute), which is
//! what paces this module.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Days, NaiveDate, Utc};
use tokio::sync::mpsc;
use tokio::time::{interval_at, Instant, MissedTickBehavior};

use super::{Emit, Event, NowGate};
use crate::broker::ig::Ig;
use crate::broker::model::{
    Direction, LevAccountsRead, LevBrokerAccount, LevHoldings, LevOperationsRead,
};
use crate::db::leverage::{
    self, LevAccount, LevBalance, LevInstrument, LevOperation, LevPosition, LevPrice,
};
use crate::db::{connections, Db};
use crate::domain::leverage::{gains_agree, totals, Holding, Side};
use crate::error::{AppError, ErrorLog};
use crate::ig::{IgClient, SOURCE};

/// How often what the account holds is read again.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// The first read of the history goes back this far.
const FIRST_HISTORY_DAYS: u64 = 365;
/// A later read starts this long before the latest operation known, so that one that was
/// written late is not missed (the ones already stored are left as they are).
const HISTORY_OVERLAP_DAYS: u64 = 7;
/// Failures of the data that are told, but are not a service that stopped answering.
pub(crate) const DATA_TOPIC: &str = "levier";

/// What a connection of a leveraged broker needs to be read.
#[derive(Clone)]
pub struct Reading {
    pub db: Db,
    /// `connections.id`.
    pub connection: String,
    pub errors: ErrorLog,
    pub emit: Emit,
}

/// Records a failure of the broker so that the connection says so (status `FAILING`).
async fn fail(reading: &Reading, topic: &str, error: &AppError) {
    reading
        .errors
        .record_error(SOURCE, topic, &error.to_string())
        .await;
}

/// What the broker says that this version cannot use, told without making the connection fail.
async fn note(reading: &Reading, message: &str) {
    reading
        .errors
        .record_error("APP", DATA_TOPIC, message)
        .await;
}

/// Where the history of an account is read from.
fn history_from(latest: Option<i64>, today: NaiveDate) -> NaiveDate {
    let back = |days: u64| today.checked_sub_days(Days::new(days)).unwrap_or(today);
    match latest.and_then(|ts| DateTime::from_timestamp(ts, 0)) {
        Some(moment) => moment
            .date_naive()
            .checked_sub_days(Days::new(HISTORY_OVERLAP_DAYS))
            .unwrap_or(today),
        None => back(FIRST_HISTORY_DAYS),
    }
}

/// What one account writes: all of it or nothing.
struct Fetched {
    account: LevBrokerAccount,
    holdings: LevHoldings,
    operations: LevOperationsRead,
}

/// Reads one account at the broker.
async fn fetch(
    ig: Ig<'_>,
    account: LevBrokerAccount,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Fetched, (&'static str, AppError)> {
    let holdings = ig
        .positions(&account.external_id)
        .await
        .map_err(|error| ("positions", error))?;
    let operations = ig
        .operations(&account.external_id, from, to)
        .await
        .map_err(|error| ("operations", error))?;
    Ok(Fetched {
        account,
        holdings,
        operations,
    })
}

/// Told when the gain in progress that Vigie computes from the positions does not fall on the
/// one the broker gives for the account (PLAN-9 D6): it is how a formula that is wrong for a type
/// of market shows itself. Nothing is said when the positions cannot be added (another currency,
/// a market without a price): Vigie does not guess.
fn gain_gap(fetched: &Fetched) -> Option<String> {
    let account = &fetched.account;
    let holdings: Vec<Holding<'_>> = fetched
        .holdings
        .positions
        .iter()
        .map(|position| Holding {
            side: match position.direction {
                Direction::Buy => Side::Buy,
                Direction::Sell => Side::Sell,
            },
            size: position.size,
            open_level: position.open_level,
            contract_size: position.contract_size,
            currency: &position.currency,
            bid: position.quote.bid,
            offer: position.quote.offer,
        })
        .collect();
    let computed = totals(&account.currency, &holdings).gain?;
    let broker = account.figures.profit_loss;
    (!gains_agree(computed, broker)).then(|| {
        format!(
            "Le gain en cours du compte « {} » calculé par Vigie ({computed:.2}) ne retombe pas sur celui d'IG ({broker:.2}).",
            account.label
        )
    })
}

/// The rows of an account, from what the broker said of it.
fn write_account(
    conn: &rusqlite::Connection,
    connection: &str,
    fetched: &Fetched,
    now: i64,
) -> Result<usize, AppError> {
    let account = &fetched.account;
    let id = crate::broker::account_id(connection, &account.external_id);
    leverage::upsert_account(
        conn,
        &LevAccount {
            id: id.clone(),
            connection_id: connection.to_owned(),
            external_id: account.external_id.clone(),
            kind: account.kind.as_str().to_owned(),
            label: account.label.clone(),
            currency: account.currency.clone(),
        },
    )?;
    leverage::add_balance(
        conn,
        &LevBalance {
            account_id: id.clone(),
            as_of: now,
            balance: account.figures.balance,
            deposit: account.figures.deposit,
            profit_loss: account.figures.profit_loss,
            available: account.figures.available,
        },
    )?;
    for position in &fetched.holdings.positions {
        leverage::upsert_instrument(
            conn,
            &LevInstrument {
                epic: position.epic.clone(),
                name: position.name.clone(),
                kind: position.market_kind.clone(),
                currency: Some(position.currency.clone()),
            },
            now,
        )?;
        leverage::upsert_price(
            conn,
            &LevPrice {
                epic: position.quote.epic.clone(),
                bid: position.quote.bid,
                offer: position.quote.offer,
                status: position.quote.status.clone(),
                as_of: now,
            },
        )?;
    }
    let positions: Vec<LevPosition> = fetched
        .holdings
        .positions
        .iter()
        .map(|position| LevPosition {
            account_id: id.clone(),
            deal_id: position.deal_id.clone(),
            epic: position.epic.clone(),
            direction: position.direction.as_str().to_owned(),
            size: position.size,
            open_level: position.open_level,
            currency: position.currency.clone(),
            contract_size: position.contract_size,
            opened_at: position.opened_at,
        })
        .collect();
    leverage::replace_positions(conn, &id, &positions)?;
    let operations: Vec<LevOperation> = fetched
        .operations
        .operations
        .iter()
        .map(|operation| LevOperation {
            id: format!("{id}:{}", operation.id),
            account_id: id.clone(),
            ts: operation.ts,
            broker_type: operation.broker_type.clone(),
            flow: operation.flow.as_str().to_owned(),
            instrument_name: operation.instrument_name.clone(),
            epic: None,
            size: operation.size,
            open_level: operation.open_level,
            close_level: operation.close_level,
            amount: operation.amount,
            currency: Some(account.currency.clone()),
            raw: operation.raw.clone(),
        })
        .collect();
    leverage::add_operations(conn, &operations)
}

/// Whether a read found all it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Every account was read and stored.
    Complete,
    /// Something failed; what was there is kept, and the failure is in the journal.
    Partial,
}

/// Reads the connection once: its accounts, then, one after the other, the positions and the
/// history of each. The failures are written to the journal; the others accounts are read all the
/// same. The connection is stamped (`last_sync_at`) only when everything was read.
pub async fn read_once(reading: &Reading, ig: Ig<'_>, now: i64) -> Outcome {
    let outcome = read_accounts(reading, ig, now).await;
    (reading.emit)(Event::ConnectionsChanged);
    outcome
}

async fn read_accounts(reading: &Reading, ig: Ig<'_>, now: i64) -> Outcome {
    let LevAccountsRead { accounts, unknown } = match ig.accounts().await {
        Ok(read) => read,
        Err(error) => {
            fail(reading, "accounts", &error).await;
            return Outcome::Partial;
        }
    };
    for other in &unknown {
        note(reading, &format!("Type de compte IG non lu : {other}")).await;
    }
    let today = Utc::now().date_naive();
    let mut complete = true;
    for account in accounts {
        let connection = reading.connection.clone();
        let id = crate::broker::account_id(&connection, &account.external_id);
        let latest = reading
            .db
            .call({
                let id = id.clone();
                move |conn| leverage::last_operation_ts(conn, &id)
            })
            .await
            .unwrap_or(None);
        let from = history_from(latest, today);
        let fetched = match fetch(ig, account, from, today).await {
            Ok(fetched) => fetched,
            Err((topic, error)) => {
                fail(reading, topic, &error).await;
                complete = false;
                continue;
            }
        };
        for problem in fetched
            .holdings
            .problems
            .iter()
            .chain(&fetched.operations.problems)
        {
            note(reading, problem).await;
        }
        if let Some(gap) = gain_gap(&fetched) {
            note(reading, &gap).await;
        }
        for kind in &fetched.operations.unknown_types {
            note(
                reading,
                &format!("Type d'opération IG inconnu, classé en « Autre » : {kind}"),
            )
            .await;
        }
        let written = reading
            .db
            .call(move |conn| {
                let tx = conn.unchecked_transaction()?;
                let added = write_account(&tx, &connection, &fetched, now)?;
                tx.commit()?;
                Ok(added)
            })
            .await;
        if let Err(error) = written {
            fail(reading, "store", &error).await;
            complete = false;
        }
    }
    if !complete {
        return Outcome::Partial;
    }
    let connection = reading.connection.clone();
    match reading
        .db
        .call(move |conn| connections::mark_synced(conn, &connection, now))
        .await
    {
        Ok(()) => Outcome::Complete,
        Err(error) => {
            fail(reading, "store", &error).await;
            Outcome::Partial
        }
    }
}

/// The state the synchronisation reports to the connection it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Logging in; tries again by itself.
    Connecting,
    Connected,
    /// IG refused the identifiers: nothing more to try until the person gives them again.
    Refused,
}

/// Opens the session: a refusal is not tried again (a wrong password tried again would only lock
/// the account), a network failure is. Returns whether the session is open.
async fn open_session(
    reading: &Reading,
    client: &IgClient,
    report: &(impl Fn(Link) + Send + Sync),
    retry_in: Duration,
) -> bool {
    loop {
        report(Link::Connecting);
        match client.login().await {
            Ok(_) => return true,
            Err(error @ AppError::Http(_)) => {
                fail(reading, "login", &error).await;
                (reading.emit)(Event::ConnectionsChanged);
                tokio::time::sleep(retry_in).await;
            }
            Err(error) => {
                fail(reading, "login", &error).await;
                report(Link::Refused);
                return false;
            }
        }
    }
}

/// Runs for as long as the connection is connected: opens the session, reads at once, then every
/// half hour or when asked. Cancelled by dropping the future.
pub async fn run(
    reading: Reading,
    client: Arc<IgClient>,
    mut requests: mpsc::UnboundedReceiver<()>,
    now: NowGate,
    report: impl Fn(Link) + Send + Sync,
    logged_in: bool,
    retry_in: Duration,
) {
    let ig = Ig { client: &client };
    // The session first, unless the person has just opened it.
    if !logged_in && !open_session(&reading, &client, &report, retry_in).await {
        return;
    }
    report(Link::Connected);
    read_once(&reading, ig, Utc::now().timestamp()).await;

    let mut every = interval_at(Instant::now() + EVERY, EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = every.tick() => {
                read_once(&reading, ig, Utc::now().timestamp()).await;
            }
            request = requests.recv() => match request {
                Some(()) => {
                    read_once(&reading, ig, Utc::now().timestamp()).await;
                    now.done();
                }
                None => break,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo;
    use crate::ig::faux_serveur::{FauxServeur, Reply};
    use crate::ig::{Credentials, Settings};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const CONNECTION: &str = "ig";

    fn client(server: &FauxServeur) -> IgClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        IgClient::with_settings(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            &server.url,
            Credentials {
                api_key: "CLE-FICTIVE".into(),
                identifier: "identifiant-fictif".into(),
                password: "mot-de-passe-fictif".into(),
            },
            Settings {
                calls_per_minute: 1000,
                quota_wait: Duration::from_millis(1),
            },
        )
    }

    /// A base with the connection of IG, and what reads it.
    async fn reading() -> (Reading, Arc<AtomicUsize>) {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| connections::ensure(conn, CONNECTION, "IG", "IG", "DEMO", 1))
            .await
            .unwrap();
        let told = Arc::new(AtomicUsize::new(0));
        let for_emit = Arc::clone(&told);
        let emit: Emit = Arc::new(move |event| {
            if matches!(event, Event::ConnectionsChanged) {
                for_emit.fetch_add(1, Ordering::Relaxed);
            }
        });
        let reading = Reading {
            errors: ErrorLog::new(db.clone(), || {}),
            db,
            connection: CONNECTION.into(),
            emit,
        };
        (reading, told)
    }

    async fn journal(reading: &Reading) -> Vec<(String, String, String)> {
        reading
            .db
            .call(|conn| repo::app_errors_recent(conn, 50))
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.source, row.topic, row.message))
            .collect()
    }

    #[tokio::test]
    async fn a_read_copies_the_accounts_their_positions_and_their_operations() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, told) = reading().await;
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        assert_eq!(outcome, Outcome::Complete);
        assert_eq!(told.load(Ordering::Relaxed), 1);
        assert!(journal(&reading).await.is_empty());

        let (accounts, first, second, rows) = reading
            .db
            .call(|conn| {
                let accounts = leverage::accounts_of(conn, CONNECTION)?;
                let first = (
                    leverage::latest_balance(conn, "ig:AAAAA")?,
                    leverage::positions_of(conn, "ig:AAAAA")?,
                    leverage::operations_of(conn, "ig:AAAAA")?,
                );
                let second = leverage::positions_of(conn, "ig:BBBBB")?;
                let rows = connections::list(conn)?;
                Ok((accounts, first, second, rows))
            })
            .await
            .unwrap();
        // Two accounts, named after the connection so that two brokers can never share one.
        assert_eq!(
            accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["ig:AAAAA", "ig:BBBBB"]
        );
        assert_eq!(accounts[0].kind, "SPREADBET");
        let balance = first.0.unwrap();
        assert_eq!(balance.as_of, 1_800_000_000);
        // The capital is the funds and the running gains; the margin is not added.
        assert_eq!(balance.capital(), 10_208.0);
        assert_eq!(first.1.len(), 2);
        assert_eq!(first.1[0].direction, "BUY");
        assert_eq!(first.1[1].direction, "SELL");
        assert_eq!(first.2.len(), 3);
        assert!(first.2.iter().all(|o| o.id.starts_with("ig:AAAAA:")));
        assert!(first.2.iter().all(|o| o.currency.as_deref() == Some("EUR")));
        assert!(second.is_empty());
        // The connection says when it was read, and that is the date of its data.
        let stamp = rows.iter().find(|r| r.id == CONNECTION).unwrap();
        assert_eq!(stamp.last_sync_at, Some(1_800_000_000));
        assert_eq!(stamp.data_as_of, Some(1_800_000_000));
        // Nothing of Trade Republic moved.
        let tr = rows.iter().find(|r| r.id == "tr").unwrap();
        assert_eq!(tr.last_sync_at, None);
    }

    #[tokio::test]
    async fn reading_twice_writes_the_operations_once_and_the_positions_as_they_are() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        // The broker now says that the second position is closed.
        let one = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/ig-samples/positions.json"),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&one).unwrap();
        let first_only = serde_json::json!({ "positions": [value["positions"][0].clone()] });
        server.route(
            "GET",
            "/positions",
            vec![Reply::json(200, &first_only.to_string())],
        );
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_600).await;
        assert_eq!(outcome, Outcome::Complete);
        let (positions, operations, balances) = reading
            .db
            .call(|conn| {
                let balances: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM lev_balances WHERE account_id = 'ig:AAAAA'",
                    [],
                    |row| row.get(0),
                )?;
                Ok((
                    leverage::positions_of(conn, "ig:AAAAA")?.len(),
                    leverage::operations_of(conn, "ig:AAAAA")?.len(),
                    balances,
                ))
            })
            .await
            .unwrap();
        assert_eq!(positions, 1);
        assert_eq!(operations, 3);
        // The figures of each read are kept, one per read.
        assert_eq!(balances, 2);
    }

    #[tokio::test]
    async fn an_account_that_fails_leaves_what_was_there_and_the_other_is_read() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        // The positions of the first account fail; the second one is read after it.
        server.route(
            "GET",
            "/positions",
            vec![
                Reply::json(500, r#"{"errorCode":"error.public-api.failure"}"#),
                Reply::json(200, r#"{"positions":[]}"#),
            ],
        );
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_900).await;
        assert_eq!(outcome, Outcome::Partial);
        let (kept, rows) = reading
            .db
            .call(|conn| {
                Ok((
                    leverage::positions_of(conn, "ig:AAAAA")?.len(),
                    connections::list(conn)?,
                ))
            })
            .await
            .unwrap();
        // What the first account held is still there, dated by the read before.
        assert_eq!(kept, 2);
        let stamp = rows.iter().find(|r| r.id == CONNECTION).unwrap();
        assert_eq!(stamp.data_as_of, Some(1_800_000_000));
        let failures = journal(&reading).await;
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert_eq!(
            (failures[0].0.as_str(), failures[0].1.as_str()),
            ("IG", "positions")
        );
        // The second account was read: its balance carries the date of the new read.
        let second = reading
            .db
            .call(|conn| leverage::latest_balance(conn, "ig:BBBBB"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second.as_of, 1_800_000_900);
    }

    #[tokio::test]
    async fn a_refused_list_of_accounts_writes_nothing_and_says_so() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/accounts",
            vec![Reply::json(
                403,
                r#"{"errorCode":"error.public-api.exceeded-api-key-allowance"}"#,
            )],
        );
        let client = client(&server);
        let (reading, told) = reading().await;
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        assert_eq!(outcome, Outcome::Partial);
        assert_eq!(told.load(Ordering::Relaxed), 1);
        let failures = journal(&reading).await;
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].0, "IG");
        let accounts = reading
            .db
            .call(|conn| leverage::accounts_of(conn, CONNECTION))
            .await
            .unwrap();
        assert!(accounts.is_empty());
        // Nothing the broker wrote reaches the journal but its public code.
        for (_, _, message) in &failures {
            assert!(!message.contains("CLE-FICTIVE") && !message.contains("mot-de-passe"));
        }
    }

    #[tokio::test]
    async fn what_this_version_does_not_know_is_told_without_failing_the_connection() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/accounts",
            vec![Reply::json(
                200,
                r#"{"accounts":[
                  {"accountId":"P1","accountName":"Actions","accountType":"PHYSICAL","balance":{"balance":1,"deposit":0,"profitLoss":0,"available":1},"currency":"EUR"},
                  {"accountId":"C1","accountName":"CFD","accountType":"CFD","balance":{"balance":2,"deposit":0,"profitLoss":0,"available":2},"currency":"EUR"}]}"#,
            )],
        );
        server.route(
            "GET",
            "/positions",
            vec![Reply::json(200, r#"{"positions":[]}"#)],
        );
        server.route(
            "GET",
            "/history/transactions",
            vec![Reply::json(
                200,
                r#"{"transactions":[{"dateUtc":"2026-12-02T10:00:00","instrumentName":"Frais","profitAndLoss":"E-1.50","transactionType":"CHRG","reference":"F1","cashTransaction":true}]}"#,
            )],
        );
        let client = client(&server);
        let (reading, _) = reading().await;
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        assert_eq!(outcome, Outcome::Complete);
        let notes = journal(&reading).await;
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes
            .iter()
            .all(|(source, topic, _)| source == "APP" && topic == DATA_TOPIC));
        // Told, but not a service that stopped answering: neither the card nor the top bar
        // says that something is failing.
        assert!(notes.iter().all(|(source, topic, _)| {
            !crate::views::connexions::service_failed_for_tests(source, topic)
        }));
        let kept = reading
            .db
            .call(|conn| leverage::operations_of(conn, "ig:C1"))
            .await
            .unwrap();
        assert_eq!((kept.len(), kept[0].flow.as_str()), (1, "OTHER"));
    }

    #[tokio::test]
    async fn a_gain_that_does_not_fall_on_the_one_of_the_broker_is_told_and_nothing_more() {
        let server = FauxServeur::standard().await;
        // The broker says -180.25 where the positions give +208.
        let accounts = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/ig-samples/accounts.json"),
        )
        .unwrap()
        .replace("\"profitLoss\": 208.0", "\"profitLoss\": -180.25");
        server.route("GET", "/accounts", vec![Reply::json(200, &accounts)]);
        let client = client(&server);
        let (reading, _) = reading().await;
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        // The read is complete, the figures of the broker are the ones stored.
        assert_eq!(outcome, Outcome::Complete);
        let notes = journal(&reading).await;
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(
            (notes[0].0.as_str(), notes[0].1.as_str()),
            ("APP", DATA_TOPIC)
        );
        assert!(
            notes[0].2.contains("Spread bet") && notes[0].2.contains("208.00"),
            "{notes:?}"
        );
        let stored = reading
            .db
            .call(|conn| leverage::latest_balance(conn, "ig:AAAAA"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.profit_loss, -180.25);
    }

    #[tokio::test]
    async fn positions_in_another_currency_are_not_compared_so_nothing_is_guessed() {
        let server = FauxServeur::standard().await;
        let dollars = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/ig-samples/positions.json"),
        )
        .unwrap()
        .replacen("\"currency\": \"EUR\"", "\"currency\": \"USD\"", 1);
        server.route(
            "GET",
            "/positions",
            vec![
                Reply::json(200, &dollars),
                Reply::json(200, r#"{"positions":[]}"#),
            ],
        );
        let client = client(&server);
        let (reading, _) = reading().await;
        // The sum would need a conversion: the sample is incoherent in euros, and nothing is said.
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        assert_eq!(outcome, Outcome::Complete);
        assert!(journal(&reading).await.is_empty());
    }

    #[test]
    fn the_history_is_read_from_a_year_back_then_from_a_week_before_the_latest_operation() {
        let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let today = day("2026-12-19");
        assert_eq!(history_from(None, today), day("2025-12-19"));
        // 2026-12-10 08:30 UTC.
        assert_eq!(history_from(Some(1_796_891_400), today), day("2026-12-03"));
    }
}
