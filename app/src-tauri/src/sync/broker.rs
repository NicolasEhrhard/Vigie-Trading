//! The broker side of the synchronisation: the accounts, the positions and the operations of a
//! connection, read through its connector (PLAN-7 lot 85), and the control of the quantities.
//! Nothing here talks to a broker by its own name.

use std::collections::{BTreeMap, HashSet};

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{paris_day, Done, Emit, Event, Synchroniser};
use crate::broker::model::{AccountKind, BrokerOperation, Holdings, KnownAccount};
use crate::broker::{Access, Links};
use crate::db::{connections, repo, Db};
use crate::domain::classify::Kind as OperationKind;
use crate::domain::positions::{position, quantities_differ, Movement};
use crate::error::AppError;

const EXPORT_OVERLAP_SECS: i64 = 7 * 86_400;
/// Start of the first export: older than any account.
const FIRST_EXPORT_DAY: (i32, u32, u32) = (2019, 1, 1);
/// How long a quantity gap must last before it is reported: an order shows in the
/// positions at once, in the export of the operations only later.
const GAP_GRACE_SECS: i64 = 2 * 3600;
const GAPS_KEY: &str = "positions.gaps";

impl Synchroniser {
    /// The connector of the connection, with the links of the account that is connected.
    fn link(&self) -> Result<Access<'_>, AppError> {
        self.context
            .connector
            .open(Links {
                channel: &self.context.channel,
                session: &self.context.session,
            })
            .ok_or_else(|| {
                AppError::Invalid(
                    "Ce courtier n'est pas lu par la synchronisation du comptant.".into(),
                )
            })
    }

    pub(super) async fn accounts(&self) {
        let result = async {
            let read = self.link()?.accounts().await?;
            for other in &read.unknown {
                let message = format!("Type de compte inconnu : {other}");
                self.record("APP", "accountPairs", &message).await;
            }
            let accounts = read.accounts;
            let connection = self.context.connection.clone();
            self.context
                .db
                .call(move |conn| {
                    for account in &accounts {
                        repo::account_save(conn, &connection, account)?;
                    }
                    Ok(())
                })
                .await
        }
        .await;
        self.report("accountPairs", result).await;
    }

    /// Tells whether the positions were read.
    pub(super) async fn portfolio(&self) -> bool {
        let result = self.read_portfolios().await;
        let read = self.report("compactPortfolioByType", result).await;
        if read {
            (self.context.emit)(Event::Done(Done::Portfolio));
        }
        read
    }

    /// The positions and the operations were both just read: the connection answers.
    pub(super) async fn whole(&self) {
        let connection = self.context.connection.clone();
        let now = Utc::now().timestamp();
        let marked = self
            .context
            .db
            .call(move |conn| connections::mark_whole(conn, &connection, now))
            .await;
        self.report("store", marked).await;
        (self.context.emit)(Event::ConnectionsChanged);
    }

    async fn read_portfolios(&self) -> Result<(), AppError> {
        let connection = self.context.connection.clone();
        let accounts = self
            .context
            .db
            .call(move |conn| repo::accounts_of(conn, &connection))
            .await?;
        for (id, kind) in accounts {
            let Some(kind) = AccountKind::of(&kind) else {
                continue;
            };
            let account = KnownAccount {
                external_id: id,
                kind,
            };
            let holdings = self.link()?.positions(&account).await?;
            // The account of the crypto-currencies has nothing of its own to read.
            if holdings.covers.is_empty() {
                continue;
            }
            tracing::info!(
                kind = %kind.as_str(),
                positions = holdings.positions.len(),
                "portfolio read"
            );
            let now = Utc::now().timestamp();
            store_holdings(
                &self.context.db,
                &self.context.connection,
                holdings,
                now,
                &self.context.emit,
            )
            .await?;
        }
        Ok(())
    }

    /// Tells whether the operations were read.
    pub(super) async fn transactions(&self) -> bool {
        let result = self.read_transactions().await;
        let read = self.report("export", result).await;
        if read {
            let check = self.check_positions().await;
            self.report("positions", check).await;
            (self.context.emit)(Event::Done(Done::Transactions));
        }
        read
    }

    /// Reports the instruments whose computed quantity differs from Trade Republic's.
    async fn check_positions(&self) -> Result<(), AppError> {
        let now = Utc::now().timestamp();
        let gaps = self
            .context
            .db
            .call(move |conn| quantity_gaps(conn, now))
            .await?;
        for message in gaps {
            self.record("APP", "positions", &message).await;
        }
        Ok(())
    }

    async fn read_transactions(&self) -> Result<(), AppError> {
        let connection = self.context.connection.clone();
        let (accounts, last) = self
            .context
            .db
            .call(move |conn| {
                Ok((
                    repo::accounts_of(conn, &connection)?,
                    repo::last_transaction_ts(conn, &connection)?,
                ))
            })
            .await?;
        let known: Vec<KnownAccount> = accounts
            .into_iter()
            .filter_map(|(id, kind)| {
                Some(KnownAccount {
                    external_id: id,
                    kind: AccountKind::of(&kind)?,
                })
            })
            .collect();
        let today = Utc::now().with_timezone(&Paris).date_naive();
        let (year, month, day) = FIRST_EXPORT_DAY;
        let from = last
            .and_then(|ts| paris_day(ts - EXPORT_OVERLAP_SECS))
            .or_else(|| NaiveDate::from_ymd_opt(year, month, day))
            .unwrap_or(today);
        let mut read = self.link()?.operations(&known, from, today).await?;
        for problem in read.problems.iter().take(10) {
            self.record(self.error_source(), "export", problem).await;
        }
        for unknown in &read.unknown_types {
            let message = format!("Type d'opération inconnu : {unknown}");
            self.record("APP", "classify", &message).await;
        }

        tracing::info!(
            %from,
            lines = read.operations.len(),
            unreadable = read.problems.len(),
            "operations exported"
        );

        let operations = std::mem::take(&mut read.operations);
        let now = Utc::now().timestamp();
        let broker = self.context.connector.broker();
        let operations = store_operations(
            &self.context.db,
            &self.context.connection,
            broker,
            operations,
            now,
            &self.context.emit,
        )
        .await?;
        let missing: HashSet<&str> = operations
            .iter()
            .filter(|o| o.kind != OperationKind::Ignore)
            .filter_map(|o| o.instrument.as_ref())
            .filter(|i| i.isin.is_none())
            .map(|i| i.code.as_str())
            .collect();
        for symbol in missing {
            let message = format!("ISIN introuvable pour une opération sur {symbol}");
            self.record("APP", "export", &message).await;
        }
        Ok(())
    }
}

/// Writes what one read of the positions says, and stamps the connection: the instruments
/// seen for the first time, then the quantities of the accounts that read replaces.
pub(crate) async fn store_holdings(
    db: &Db,
    connection: &str,
    holdings: Holdings,
    now: i64,
    emit: &Emit,
) -> Result<(), AppError> {
    // An empty read replaces nothing and says nothing about the connection.
    if holdings.covers.is_empty() {
        return Ok(());
    }
    let mut rows = Vec::new();
    let mut instruments = Vec::new();
    for position in holdings.positions {
        let Some(isin) = position.instrument.isin else {
            continue;
        };
        rows.push((position.account, isin.clone(), position.quantity));
        instruments.push((
            isin,
            position.instrument.name,
            position.instrument.nature.as_str(),
        ));
    }
    let replaced = holdings.covers;
    let connection = connection.to_owned();
    db.call(move |conn| {
        for (isin, name, kind) in &instruments {
            repo::instrument_seed(conn, isin, name, kind)?;
        }
        repo::positions_replace_for(conn, &connection, &replaced, &rows, now)?;
        connections::mark_synced(conn, &connection, now)
    })
    .await?;
    emit(Event::ConnectionsChanged);
    Ok(())
}

/// Writes the operations a connector read, and stamps the connection. A line that names only
/// the code of its instrument (a crypto-currency by its symbol) finds its sheet again through
/// the aliases of the broker. Gives the operations back, as written.
pub(crate) async fn store_operations(
    db: &Db,
    connection: &str,
    broker: &'static str,
    mut operations: Vec<BrokerOperation>,
    now: i64,
    emit: &Emit,
) -> Result<Vec<BrokerOperation>, AppError> {
    let connection = connection.to_owned();
    let operations = db
        .call(move |conn| {
            for instrument in operations
                .iter_mut()
                .filter_map(|o| o.instrument.as_mut())
                .filter(|i| i.isin.is_none())
            {
                instrument.isin = repo::isin_by_alias(conn, broker, &instrument.code)?;
            }
            repo::transactions_upsert_for(conn, &connection, &operations)?;
            connections::mark_synced(conn, &connection, now)?;
            Ok(operations)
        })
        .await?;
    emit(Event::ConnectionsChanged);
    Ok(operations)
}

/// A quantity gap, kept between synchronisations and between launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Gap {
    computed: f64,
    trade_republic: f64,
    /// Unix seconds: when these two quantities were first seen apart.
    since: i64,
    reported: bool,
}

/// The gaps seen at the last check, by account and ISIN.
type Gaps = BTreeMap<(String, String), Gap>;

/// Updates the kept gaps with those `found` now, as (computed, Trade Republic). Returns
/// the new gaps to keep, and those to report now: seen for `GAP_GRACE_SECS` at least,
/// and not reported yet. Other quantities on either side start the wait again.
fn follow_gaps(
    kept: &Gaps,
    found: BTreeMap<(String, String), (f64, f64)>,
    now: i64,
) -> (Gaps, Vec<(String, String)>) {
    let mut gaps = Gaps::new();
    let mut to_report = Vec::new();
    for (key, (computed, trade_republic)) in found {
        let mut gap = match kept.get(&key) {
            Some(gap)
                if !quantities_differ(gap.computed, computed)
                    && !quantities_differ(gap.trade_republic, trade_republic) =>
            {
                gap.clone()
            }
            _ => Gap {
                computed,
                trade_republic,
                since: now,
                reported: false,
            },
        };
        if !gap.reported && now - gap.since >= GAP_GRACE_SECS {
            gap.reported = true;
            to_report.push(key.clone());
        }
        gaps.insert(key, gap);
    }
    (gaps, to_report)
}

/// One message per instrument and account whose quantities have disagreed for a while,
/// once. Trade Republic shows a new position at once but its export only later: a gap
/// that soon closes is that delay, not a mistake.
pub(crate) fn quantity_gaps(conn: &Connection, now: i64) -> Result<Vec<String>, AppError> {
    // A broker read from a file is checked when its file is, not here.
    let trade_republic_only = repo::Whose::of(crate::broker::catalogue::TRADE_REPUBLIC_CONNECTION);
    let mut quantities: BTreeMap<(String, String), (Vec<Movement>, f64)> = BTreeMap::new();
    for (account, isin, movement) in repo::movements(conn, &trade_republic_only)? {
        quantities
            .entry((account, isin))
            .or_default()
            .0
            .push(movement);
    }
    for row in repo::held(conn, &trade_republic_only)? {
        quantities.entry((row.account_id, row.isin)).or_default().1 = row.qty;
    }
    let rounded = |qty: f64| (qty * 1e6).round() / 1e6;
    let found = quantities
        .into_iter()
        .map(|(key, (movements, trade_republic))| {
            (
                key,
                (rounded(position(&movements).qty), rounded(trade_republic)),
            )
        })
        .filter(|(_, (computed, trade_republic))| quantities_differ(*computed, *trade_republic))
        .collect();
    // Unreadable (written by another version): every gap waits again.
    let kept: Vec<((String, String), Gap)> = repo::setting_get(conn, GAPS_KEY)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let (gaps, to_report) = follow_gaps(&kept.into_iter().collect(), found, now);
    let json = serde_json::to_string(&gaps.iter().collect::<Vec<_>>())
        .map_err(|error| AppError::Invalid(error.to_string()))?;
    repo::setting_set(conn, GAPS_KEY, &json)?;
    let mut messages = Vec::new();
    for key in to_report {
        let gap = &gaps[&key];
        let isin = key.1;
        let name = repo::instrument_get(conn, &isin)?.map_or(isin, |row| row.name);
        messages.push(format!(
            "Écart de quantité sur {name} : calcul {}, Trade Republic {}",
            gap.computed, gap.trade_republic
        ));
    }
    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(computed: f64, trade_republic: f64) -> BTreeMap<(String, String), (f64, f64)> {
        BTreeMap::from([(
            ("CTO".into(), "IE000TZ4SIN6".into()),
            (computed, trade_republic),
        )])
    }

    #[test]
    fn reports_a_gap_once_after_it_lasted() {
        let start = 1_000_000;
        let (kept, reported) = follow_gaps(&Gaps::new(), found(640.0, 720.0), start);
        assert!(reported.is_empty());
        let (kept, reported) = follow_gaps(&kept, found(640.0, 720.0), start + 3600);
        assert!(reported.is_empty());
        let (kept, reported) = follow_gaps(&kept, found(640.0, 720.0), start + GAP_GRACE_SECS);
        assert_eq!(reported.len(), 1);
        let (_, reported) = follow_gaps(&kept, found(640.0, 720.0), start + 3 * GAP_GRACE_SECS);
        assert!(reported.is_empty());
    }

    #[test]
    fn forgets_a_gap_that_closed_and_waits_again_when_it_changes() {
        let start = 1_000_000;
        let (kept, _) = follow_gaps(&Gaps::new(), found(640.0, 720.0), start);
        // The purchase reached the export: nothing is kept any more.
        let (closed, _) = follow_gaps(&kept, BTreeMap::new(), start + 600);
        assert!(closed.is_empty());
        // Another order before the export: the wait starts again.
        let (kept, _) = follow_gaps(&kept, found(640.0, 800.0), start + 3600);
        let (_, reported) = follow_gaps(&kept, found(640.0, 800.0), start + GAP_GRACE_SECS);
        assert!(reported.is_empty());
        let (_, reported) = follow_gaps(&kept, found(640.0, 800.0), start + 3600 + GAP_GRACE_SECS);
        assert_eq!(reported.len(), 1);
    }

    #[test]
    fn keeps_the_gaps_between_launches() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT);")
            .unwrap();
        let (gaps, _) = follow_gaps(&Gaps::new(), found(640.0, 720.0), 5);
        let json = serde_json::to_string(&gaps.iter().collect::<Vec<_>>()).unwrap();
        repo::setting_set(&conn, GAPS_KEY, &json).unwrap();
        let read: Vec<((String, String), Gap)> =
            serde_json::from_str(&repo::setting_get(&conn, GAPS_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(read.into_iter().collect::<Gaps>(), gaps);
    }

    const NOW: i64 = 1_797_339_600;

    fn sample_text(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/tr-samples")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    fn known(id: &str, kind: AccountKind) -> KnownAccount {
        KnownAccount {
            external_id: id.into(),
            kind,
        }
    }

    async fn base_with_accounts() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            for (id, kind) in [("ACC1", "CTO"), ("ACC2", "PEA"), ("CRYPTO", "CRYPTO")] {
                repo::account_upsert(conn, id, kind, kind)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        db
    }

    async fn last_sync(db: &Db) -> Option<i64> {
        db.call(|conn| Ok(connections::list(conn)?[0].last_sync_at))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_replayed_export_writes_its_operations_and_stamps_the_connection() {
        let db = base_with_accounts().await;
        assert_eq!(last_sync(&db).await, None);
        let accounts = [
            known("ACC2", AccountKind::Pea),
            known("ACC1", AccountKind::Cto),
        ];
        let read = crate::broker::trade_republic::parse_csv(&sample_text("export.csv"), &accounts)
            .unwrap();
        let written = store_operations(
            &db,
            "tr",
            "TRADE_REPUBLIC",
            read.operations,
            NOW,
            &crate::sync::silent(),
        )
        .await
        .unwrap();
        assert_eq!(written.len(), 29);
        let count = db
            .call(|conn| {
                Ok(
                    conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| {
                        r.get::<_, i64>(0)
                    })?,
                )
            })
            .await
            .unwrap();
        assert_eq!(count, 29);
        assert_eq!(last_sync(&db).await, Some(NOW));
    }

    #[tokio::test]
    async fn a_crypto_named_by_its_symbol_alone_finds_its_sheet_through_the_aliases() {
        let db = base_with_accounts().await;
        db.call(|conn| {
            repo::instrument_save(
                conn,
                &repo::InstrumentRow {
                    isin: "XF000BTC0017".into(),
                    name: "Bitcoin".into(),
                    kind: "CRYPTO".into(),
                    tr_exchange: None,
                    tr_symbol: Some("BTC".into()),
                    pea_eligible: None,
                    updated_at: 1,
                },
            )
        })
        .await
        .unwrap();
        let header = "datetime,account_type,type,asset_class,symbol,shares,price,amount,fee,tax,currency,description,transaction_id";
        let line = "2026-11-02T10:00:00Z,DEFAULT,BUY,CRYPTO,BTC,0.5,60000,-30000,,,EUR,,b1";
        let accounts = [known("ACC1", AccountKind::Cto)];
        let read =
            crate::broker::trade_republic::parse_csv(&format!("{header}\n{line}\n"), &accounts)
                .unwrap();
        assert!(read.operations[0]
            .instrument
            .as_ref()
            .unwrap()
            .isin
            .is_none());
        let written = store_operations(
            &db,
            "tr",
            "TRADE_REPUBLIC",
            read.operations,
            NOW,
            &crate::sync::silent(),
        )
        .await
        .unwrap();
        assert_eq!(
            written[0].instrument.as_ref().unwrap().isin.as_deref(),
            Some("XF000BTC0017")
        );
        let isin: Option<String> = db
            .call(|conn| Ok(conn.query_row("SELECT isin FROM transactions", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(isin.as_deref(), Some("XF000BTC0017"));
    }

    #[tokio::test]
    async fn a_read_of_the_cto_replaces_its_positions_and_the_crypto_ones() {
        let db = base_with_accounts().await;
        let portfolio =
            serde_json::from_str(&sample_text("compactPortfolioByType-ACC1.json")).unwrap();
        let holdings = crate::broker::trade_republic::holdings_from(
            &known("ACC1", AccountKind::Cto),
            portfolio,
        );
        let announced = holdings.positions.len();
        store_holdings(&db, "tr", holdings, NOW, &crate::sync::silent())
            .await
            .unwrap();
        let held = db
            .call(|conn| {
                Ok(
                    conn.query_row("SELECT COUNT(*) FROM broker_positions", [], |r| {
                        r.get::<_, i64>(0)
                    })?,
                )
            })
            .await
            .unwrap();
        assert_eq!(held as usize, announced);
        assert_eq!(last_sync(&db).await, Some(NOW));

        // The account of the crypto-currencies has no read of its own: nothing is written, and
        // the connection is not stamped by a read that did not happen.
        let db = base_with_accounts().await;
        store_holdings(&db, "tr", Holdings::default(), NOW, &crate::sync::silent())
            .await
            .unwrap();
        assert_eq!(last_sync(&db).await, None);
    }
}
