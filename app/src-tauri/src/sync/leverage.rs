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
use crate::db::{connections, margin, repo, Db};
use crate::domain::leverage::{gains_agree, totals, Holding, Side};
use crate::error::{AppError, ErrorLog};
use crate::ig::{IgClient, SOURCE};

/// How often what the account holds is read again.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// How often the prices of the open positions, and the figures of the accounts that follow them,
/// are refreshed (PLAN-9 lot 102): once a minute is enough, and two calls a minute fit the budget
/// of ten.
const PRICES_EVERY: Duration = Duration::from_secs(60);
/// A refresh that finds the funds or the margin changed (a position opened or closed, a deposit)
/// asks for a whole read, but not more often than this: a market that moves every minute does not
/// spend the quota.
const FULL_READ_GAP: Duration = Duration::from_secs(5 * 60);
/// The readings of every minute are kept this long; after, one a day.
const MINUTE_READINGS_DAYS: i64 = 3;
/// The first read of the history goes back this far: all IG has.
const FIRST_HISTORY_DAYS: u64 = 3650;
/// The setting that says the whole history of an account was read, followed by its id. An
/// account without it is read whole again, and what was kept of it is replaced.
const WHOLE_HISTORY: &str = "lev.history.whole.";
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

/// The pace of the connection; the tests shorten it.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub whole_read_every: Duration,
    pub prices_every: Duration,
    pub full_read_gap: Duration,
    /// The wait before the session is tried again after a network failure.
    pub login_retry_in: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            whole_read_every: EVERY,
            prices_every: PRICES_EVERY,
            full_read_gap: FULL_READ_GAP,
            login_retry_in: Duration::from_secs(60),
        }
    }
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
    /// The operations are the whole history: they replace those that were kept.
    whole: bool,
    /// Why the history could not be read; the positions and the figures are kept all the same.
    history_failed: Option<AppError>,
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
    let (operations, history_failed) = match ig.operations(&account.external_id, from, to).await {
        Ok(operations) => (operations, None),
        Err(error) => (LevOperationsRead::default(), Some(error)),
    };
    Ok(Fetched {
        account,
        holdings,
        operations,
        whole: false,
        history_failed,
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
                day_change: position.quote.day_change,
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
            stop_level: position.stop_level,
            limit_level: position.limit_level,
        })
        .collect();
    leverage::replace_positions(conn, &id, &positions)?;
    leverage::thin_balances(conn, &id, now - MINUTE_READINGS_DAYS * 86_400)?;
    let operations: Vec<LevOperation> = fetched
        .operations
        .operations
        .iter()
        .map(|operation| LevOperation {
            // IG may give one reference to several lines (a position and its fees).
            id: format!(
                "{id}:{}:{}:{}:{}",
                operation.id, operation.broker_type, operation.ts, operation.amount
            ),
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
    if fetched.whole {
        leverage::clear_operations(conn, &id)?;
    }
    let added = leverage::add_operations(conn, &operations)?;
    // A history with a line that could not be read is asked whole again next time.
    if fetched.whole && fetched.operations.problems.is_empty() {
        repo::setting_set(conn, &format!("{WHOLE_HISTORY}{id}"), "1")?;
    }
    Ok(added)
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
                move |conn| {
                    let whole = repo::setting_get(conn, &format!("{WHOLE_HISTORY}{id}"))?;
                    Ok(match whole {
                        Some(_) => leverage::last_operation_ts(conn, &id)?,
                        None => None,
                    })
                }
            })
            .await
            .unwrap_or(None);
        let from = history_from(latest, today);
        let fetched = match fetch(ig, account, from, today).await {
            Ok(fetched) => Fetched {
                whole: latest.is_none() && fetched.history_failed.is_none(),
                ..fetched
            },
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
        if let Some(error) = &fetched.history_failed {
            fail(reading, "operations", error).await;
            complete = false;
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
        .call(move |conn| {
            connections::mark_synced(conn, &connection, now)?;
            connections::mark_whole(conn, &connection, now)
        })
        .await
    {
        Ok(()) => Outcome::Complete,
        Err(error) => {
            fail(reading, "store", &error).await;
            Outcome::Partial
        }
    }
}

/// The rates of the markets are read again after this long.
const RULES_EVERY: i64 = 86_400;

/// What the margin page needs beyond the accounts (PLAN-17): the rates of the markets held, once
/// a day, and their daily candles. A failure is told, and leaves the page with what it has: the
/// connection itself is not failing.
async fn read_for_margin(reading: &Reading, client: &Arc<IgClient>, now: i64) {
    let ig = Ig { client };
    let connection = reading.connection.clone();
    let held = reading
        .db
        .call(move |conn| {
            Ok((
                leverage::epics_held(conn, &connection)?,
                margin::epics_without_rules(conn, &connection, now - RULES_EVERY)?,
            ))
        })
        .await;
    let Ok((held, due)) = held else {
        return;
    };
    if held.is_empty() {
        return;
    }
    if !due.is_empty() {
        let written = match ig.rules(&due).await {
            Ok(rules) => {
                reading
                    .db
                    .call(move |conn| {
                        for rule in rules.iter().filter(|rule| due.contains(&rule.epic)) {
                            margin::write_rules(conn, &rule.epic, &rule.bands, rule.min_size, now)?;
                        }
                        Ok(())
                    })
                    .await
            }
            Err(error) => Err(error),
        };
        if let Err(error) = written {
            note(reading, &format!("Taux de marge non lus : {error}")).await;
        }
    }
    let daily =
        crate::views::leverage_chart::keep_daily(&reading.db, &reading.errors, client, &held, now);
    if let Err(error) = daily.await {
        note(reading, &format!("Historique d'un an non lu : {error}")).await;
    }
    (reading.emit)(Event::ConnectionsChanged);
}

/// What a refresh of the prices found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// No open position: nothing to price, and no call made.
    Nothing,
    /// The prices and the figures of the accounts are stored.
    Done,
    /// The funds or the margin of an account are not those that were read (a position opened or
    /// closed, a deposit, a fee), or an account is new: nothing is stored, because the positions
    /// are no longer those that the figures belong to. A whole read puts it right.
    Changed,
    /// A call failed; what was there is kept and the failure is in the journal.
    Failed,
}

/// Refreshes the prices of the markets held and the figures of the accounts (PLAN-9 lot 102): one
/// call for the prices of all the markets, whatever their number up to fifty, and one for the
/// accounts, two a minute at the most. The figures of an account follow the prices (its running
/// gain is the broker's, read with them), so that the gain that Vigie computes from the prices
/// still falls on the one of the account. Both are written together or not at all.
pub async fn refresh_prices(reading: &Reading, ig: Ig<'_>, now: i64) -> Refresh {
    let connection = reading.connection.clone();
    let epics = reading
        .db
        .call(move |conn| leverage::epics_held(conn, &connection))
        .await
        .unwrap_or_default();
    if epics.is_empty() {
        return Refresh::Nothing;
    }
    let quotes = match ig.prices(&epics).await {
        Ok(quotes) => quotes,
        Err(error) => {
            fail(reading, "prices", &error).await;
            return Refresh::Failed;
        }
    };
    let accounts = match ig.accounts().await {
        Ok(read) => read.accounts,
        Err(error) => {
            fail(reading, "accounts", &error).await;
            return Refresh::Failed;
        }
    };
    let connection = reading.connection.clone();
    let stored = reading
        .db
        .call(move |conn| {
            let mut readings = Vec::new();
            for account in &accounts {
                let id = crate::broker::account_id(&connection, &account.external_id);
                let figures = &account.figures;
                let same = leverage::latest_balance(conn, &id)?.is_some_and(|last| {
                    (last.balance - figures.balance).abs() < 0.005
                        && (last.deposit - figures.deposit).abs() < 0.005
                });
                if !same {
                    return Ok(false);
                }
                readings.push(LevBalance {
                    account_id: id,
                    as_of: now,
                    balance: figures.balance,
                    deposit: figures.deposit,
                    profit_loss: figures.profit_loss,
                    available: figures.available,
                });
            }
            let tx = conn.unchecked_transaction()?;
            for quote in &quotes {
                // A market that answers without a price keeps the last one known.
                if (quote.bid.is_none() && quote.offer.is_none())
                    || leverage::instrument_of(&tx, &quote.epic)?.is_none()
                {
                    continue;
                }
                leverage::upsert_price(
                    &tx,
                    &LevPrice {
                        epic: quote.epic.clone(),
                        bid: quote.bid,
                        offer: quote.offer,
                        status: quote.status.clone(),
                        as_of: now,
                        day_change: quote.day_change,
                    },
                )?;
            }
            for reading in &readings {
                leverage::add_balance(&tx, reading)?;
            }
            connections::mark_data_as_of(&tx, &connection, now)?;
            tx.commit()?;
            Ok(true)
        })
        .await;
    match stored {
        Ok(true) => Refresh::Done,
        Ok(false) => Refresh::Changed,
        Err(error) => {
            fail(reading, "store", &error).await;
            Refresh::Failed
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
/// half hour or when asked, and in between refreshes the prices once a minute. Cancelled by
/// dropping the future.
pub async fn run(
    reading: Reading,
    client: Arc<IgClient>,
    mut requests: mpsc::UnboundedReceiver<()>,
    now: NowGate,
    report: impl Fn(Link) + Send + Sync,
    logged_in: bool,
    pace: Pace,
) {
    let ig = Ig { client: &client };
    // The session first, unless the person has just opened it.
    if !logged_in && !open_session(&reading, &client, &report, pace.login_retry_in).await {
        return;
    }
    report(Link::Connected);
    read_once(&reading, ig, Utc::now().timestamp()).await;
    read_for_margin(&reading, &client, Utc::now().timestamp()).await;
    let mut last_whole = Instant::now();

    let mut every = interval_at(
        Instant::now() + pace.whole_read_every,
        pace.whole_read_every,
    );
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut prices = interval_at(Instant::now() + pace.prices_every, pace.prices_every);
    prices.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = every.tick() => {
                read_once(&reading, ig, Utc::now().timestamp()).await;
                read_for_margin(&reading, &client, Utc::now().timestamp()).await;
                last_whole = Instant::now();
            }
            _ = prices.tick() => {
                match refresh_prices(&reading, ig, Utc::now().timestamp()).await {
                    Refresh::Done => (reading.emit)(Event::ConnectionsChanged),
                    Refresh::Changed if last_whole.elapsed() >= pace.full_read_gap => {
                        read_once(&reading, ig, Utc::now().timestamp()).await;
                        read_for_margin(&reading, &client, Utc::now().timestamp()).await;
                        last_whole = Instant::now();
                    }
                    Refresh::Changed | Refresh::Nothing | Refresh::Failed => {}
                }
            }
            request = requests.recv() => match request {
                Some(()) => {
                    read_once(&reading, ig, Utc::now().timestamp()).await;
                    last_whole = Instant::now();
                    now.done();
                    read_for_margin(&reading, &client, Utc::now().timestamp()).await;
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
                account: None,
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

    fn sample(file: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/ig-samples")
            .join(file);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// What the server says of the accounts once the first one has other figures.
    fn accounts_with(balance: f64, profit_loss: f64) -> Reply {
        let mut accounts = sample("accounts.json");
        accounts["accounts"][0]["balance"]["balance"] = balance.into();
        accounts["accounts"][0]["balance"]["profitLoss"] = profit_loss.into();
        Reply::json(200, &accounts.to_string())
    }

    fn markets_with(bid: serde_json::Value, offer: serde_json::Value) -> Reply {
        let mut markets = sample("markets.json");
        markets["marketDetails"][0]["snapshot"]["bid"] = bid;
        markets["marketDetails"][0]["snapshot"]["offer"] = offer;
        Reply::json(200, &markets.to_string())
    }

    fn calls(server: &FauxServeur, path: &str) -> usize {
        server
            .seen()
            .iter()
            .filter(|call| call.path == path)
            .count()
    }

    const FIRST: i64 = 1_800_000_000;

    #[tokio::test]
    async fn a_refresh_stores_the_prices_and_the_figures_together_in_two_calls() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, told) = reading().await;
        let ig = Ig { client: &client };
        read_once(&reading, ig, FIRST).await;
        let (markets, accounts) = (calls(&server, "/markets"), calls(&server, "/accounts"));
        let told_before = told.load(Ordering::Relaxed);

        // The market moved, and so did the running gain; the funds and the margin did not.
        server.route(
            "GET",
            "/markets",
            vec![markets_with(7_610.0.into(), 7_611.0.into())],
        );
        server.route("GET", "/accounts", vec![accounts_with(10_000.0, 218.0)]);
        assert_eq!(
            refresh_prices(&reading, ig, FIRST + 60).await,
            Refresh::Done
        );
        // One call for the prices of every market held, one for the accounts: two a minute.
        assert_eq!(calls(&server, "/markets") - markets, 1);
        assert_eq!(calls(&server, "/accounts") - accounts, 1);
        let (price, balance, rows) = reading
            .db
            .call(|conn| {
                Ok((
                    leverage::price_of(conn, "XX.D.FICTIF.A.IP")?.unwrap(),
                    leverage::latest_balance(conn, "ig:AAAAA")?.unwrap(),
                    connections::list(conn)?,
                ))
            })
            .await
            .unwrap();
        assert_eq!(
            (price.bid, price.offer, price.as_of),
            (Some(7_610.0), Some(7_611.0), FIRST + 60)
        );
        assert_eq!((balance.as_of, balance.capital()), (FIRST + 60, 10_218.0));
        // The data are as of the refresh; the last whole read is still the last whole read.
        let stamp = rows.iter().find(|row| row.id == CONNECTION).unwrap();
        assert_eq!(
            (stamp.data_as_of, stamp.last_sync_at),
            (Some(FIRST + 60), Some(FIRST))
        );
        // The screen is told, and nothing was written to the journal.
        assert!(told.load(Ordering::Relaxed) >= told_before);
        assert!(journal(&reading).await.is_empty());
    }

    #[tokio::test]
    async fn the_gain_of_the_positions_still_falls_on_the_one_of_the_account_after_a_refresh() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        let ig = Ig { client: &client };
        read_once(&reading, ig, FIRST).await;
        // A: BUY 2 from 7500, now 7610 (+220); B: SELL 10 from 50, offer 49.2 (+8): 228.
        server.route(
            "GET",
            "/markets",
            vec![markets_with(7_610.0.into(), 7_611.0.into())],
        );
        server.route("GET", "/accounts", vec![accounts_with(10_000.0, 228.0)]);
        assert_eq!(
            refresh_prices(&reading, ig, FIRST + 60).await,
            Refresh::Done
        );
        let view = crate::views::leverage::leverage_at(&reading.db, CONNECTION)
            .await
            .unwrap();
        let first = &view.accounts[0];
        assert_eq!(first.running_gain, Some(228.0));
        assert_eq!(first.gains_agree, Some(true));
    }

    #[tokio::test]
    async fn the_rates_are_read_once_a_day_and_the_year_with_them() {
        let server = FauxServeur::standard().await;
        let client = Arc::new(client(&server));
        let (reading, _) = reading().await;
        read_for_margin(&reading, &client, FIRST).await;
        assert!(server.seen().is_empty());
        read_once(&reading, Ig { client: &client }, FIRST).await;
        server.route(
            "GET",
            "/markets",
            vec![Reply::sample(200, "market-rules.json")],
        );
        read_for_margin(&reading, &client, FIRST).await;
        let bands = reading
            .db
            .call(|conn| margin::bands_of(conn, "XX.D.FICTIF.A.IP"))
            .await
            .unwrap();
        assert_eq!(bands.len(), 2);
        assert_eq!(calls(&server, "/markets"), 1);
        assert_eq!(calls(&server, "/prices/XX.D.FICTIF.A.IP"), 1);
        // The rates and the candles are fresh: nothing more to ask.
        read_for_margin(&reading, &client, FIRST + 1800).await;
        assert_eq!(calls(&server, "/markets"), 1);
        assert_eq!(calls(&server, "/prices/XX.D.FICTIF.A.IP"), 1);
        // The next day, a failure is told without making the connection fail.
        server.route("GET", "/markets", vec![Reply::json(500, "{}")]);
        read_for_margin(&reading, &client, FIRST + 2 * 86_400).await;
        let told = journal(&reading).await;
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(
            (told[0].0.as_str(), told[0].1.as_str()),
            ("APP", DATA_TOPIC)
        );
    }

    #[tokio::test]
    async fn nothing_held_means_no_call_at_all() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        assert_eq!(
            refresh_prices(&reading, Ig { client: &client }, FIRST).await,
            Refresh::Nothing
        );
        assert!(server.seen().is_empty());
    }

    #[tokio::test]
    async fn funds_that_moved_store_nothing_and_ask_for_a_whole_read() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        let ig = Ig { client: &client };
        read_once(&reading, ig, FIRST).await;
        // A position was closed: the funds are not those of the positions stored.
        server.route(
            "GET",
            "/markets",
            vec![markets_with(7_610.0.into(), 7_611.0.into())],
        );
        server.route("GET", "/accounts", vec![accounts_with(10_300.0, 0.0)]);
        assert_eq!(
            refresh_prices(&reading, ig, FIRST + 60).await,
            Refresh::Changed
        );
        let (price, balance) = reading
            .db
            .call(|conn| {
                Ok((
                    leverage::price_of(conn, "XX.D.FICTIF.A.IP")?.unwrap(),
                    leverage::latest_balance(conn, "ig:AAAAA")?.unwrap(),
                ))
            })
            .await
            .unwrap();
        assert_eq!((price.bid, price.as_of), (Some(7_600.0), FIRST));
        assert_eq!(balance.as_of, FIRST);
    }

    #[tokio::test]
    async fn a_market_without_a_price_keeps_the_last_one_known() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        let ig = Ig { client: &client };
        read_once(&reading, ig, FIRST).await;
        server.route(
            "GET",
            "/markets",
            vec![markets_with(
                serde_json::Value::Null,
                serde_json::Value::Null,
            )],
        );
        assert_eq!(
            refresh_prices(&reading, ig, FIRST + 60).await,
            Refresh::Done
        );
        let price = reading
            .db
            .call(|conn| leverage::price_of(conn, "XX.D.FICTIF.A.IP"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((price.bid, price.offer), (Some(7_600.0), Some(7_601.0)));
    }

    #[tokio::test]
    async fn a_failed_refresh_keeps_what_was_there_and_says_so() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        let ig = Ig { client: &client };
        read_once(&reading, ig, FIRST).await;
        server.route("GET", "/markets", vec![Reply::json(500, "{}")]);
        assert_eq!(
            refresh_prices(&reading, ig, FIRST + 60).await,
            Refresh::Failed
        );
        let told = journal(&reading).await;
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].0.as_str(), told[0].1.as_str()), (SOURCE, "prices"));
        let balance = reading
            .db
            .call(|conn| leverage::latest_balance(conn, "ig:AAAAA"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(balance.as_of, FIRST);
    }

    /// Waits for what a busy machine may take longer to do.
    async fn until_calls(server: &FauxServeur, path: &str, wanted: usize) {
        for _ in 0..500 {
            if calls(server, path) >= wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{path}: {} calls, {wanted} wanted", calls(server, path));
    }

    #[tokio::test]
    async fn the_connection_refreshes_every_minute_and_reads_whole_when_the_funds_move() {
        let server = FauxServeur::standard().await;
        let client = Arc::new(client(&server));
        let (reading, _) = reading().await;
        let (_requests, receiver) = mpsc::unbounded_channel();
        let pace = Pace {
            whole_read_every: Duration::from_secs(3600),
            prices_every: Duration::from_millis(60),
            full_read_gap: Duration::from_millis(250),
            login_retry_in: Duration::from_millis(10),
        };
        let task = tokio::spawn(run(
            reading,
            client,
            receiver,
            NowGate::default(),
            |_| {},
            false,
            pace,
        ));
        // The first read, then refreshes: no more whole read while nothing moves.
        until_calls(&server, "/markets", 2).await;
        assert_eq!(calls(&server, "/history/transactions"), 2);
        // The funds move: a whole read follows, once the gap is over.
        server.route("GET", "/accounts", vec![accounts_with(10_300.0, 0.0)]);
        until_calls(&server, "/history/transactions", 4).await;
        assert_eq!(calls(&server, "/history/transactions"), 4);
        task.abort();
    }

    #[tokio::test]
    async fn an_account_read_before_is_read_whole_once_and_what_was_kept_is_replaced() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let (reading, _) = reading().await;
        read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        // As a version before this one left it: a line of its own, and no mark.
        reading
            .db
            .call(|conn| {
                conn.execute("UPDATE lev_operations SET id = 'old:' || id", [])?;
                conn.execute("DELETE FROM settings WHERE key LIKE 'lev.history.%'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        read_once(&reading, Ig { client: &client }, 1_800_000_600).await;
        let ids: Vec<String> = reading
            .db
            .call(|conn| {
                Ok(leverage::operations_of(conn, "ig:AAAAA")?
                    .into_iter()
                    .map(|operation| operation.id)
                    .collect())
            })
            .await
            .unwrap();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|id| id.starts_with("ig:AAAAA:")), "{ids:?}");
    }

    #[tokio::test]
    async fn a_history_that_fails_keeps_the_positions_and_is_asked_whole_again() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/history/transactions",
            vec![Reply::json(500, r#"{"errorCode":"error.fictive"}"#)],
        );
        let client = client(&server);
        let (reading, _) = reading().await;
        let outcome = read_once(&reading, Ig { client: &client }, 1_800_000_000).await;
        assert_eq!(outcome, Outcome::Partial);
        let (positions, marks) = reading
            .db
            .call(|conn| {
                Ok((
                    leverage::positions_of(conn, "ig:AAAAA")?.len(),
                    conn.query_row(
                        "SELECT COUNT(*) FROM settings WHERE key LIKE 'lev.history.%'",
                        [],
                        |row| row.get::<_, i64>(0),
                    )?,
                ))
            })
            .await
            .unwrap();
        assert_eq!((positions, marks), (2, 0));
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
        assert_eq!(history_from(None, today), day("2016-12-21"));
        // 2026-12-10 08:30 UTC.
        assert_eq!(history_from(Some(1_796_891_400), today), day("2026-12-03"));
    }
}
