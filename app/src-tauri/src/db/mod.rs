pub mod bank;
pub mod choices;
pub mod connections;
pub mod expectations;
pub mod funds;
pub mod imports;
pub mod insurance;
pub mod leverage;
pub mod margin;
pub mod quotes;
pub mod repo;

use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use crate::error::AppError;

const SCHEMA: &str = include_str!("schema.sql");
const MIGRATION_V2: &str = include_str!("migrate_v2.sql");
const MIGRATION_V3: &str = include_str!("migrate_v3.sql");
const MIGRATION_V4: &str = include_str!("migrate_v4.sql");
const MIGRATION_V5: &str = include_str!("migrate_v5.sql");
const MIGRATION_V6: &str = include_str!("migrate_v6.sql");
const MIGRATION_V7: &str = include_str!("migrate_v7.sql");
const MIGRATION_V8: &str = include_str!("migrate_v8.sql");
const MIGRATION_V9: &str = include_str!("migrate_v9.sql");
const MIGRATION_V10: &str = include_str!("migrate_v10.sql");
const MIGRATION_V11: &str = include_str!("migrate_v11.sql");
const MIGRATION_V12: &str = include_str!("migrate_v12.sql");
const MIGRATION_V13: &str = include_str!("migrate_v13.sql");
const MIGRATION_V14: &str = include_str!("migrate_v14.sql");
const MIGRATION_V15: &str = include_str!("migrate_v15.sql");
const MIGRATION_V16: &str = include_str!("migrate_v16.sql");
const MIGRATION_V17: &str = include_str!("migrate_v17.sql");
const MIGRATION_V18: &str = include_str!("migrate_v18.sql");
const SCHEMA_VERSION: i64 = 18;

/// The single SQLite connection of the application.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, AppError> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        // A later version of Vigie may have changed what these tables mean.
        if version > SCHEMA_VERSION {
            return Err(AppError::NewerDatabase(version));
        }
        if version < SCHEMA_VERSION {
            let tx = conn.transaction()?;
            if version == 0 {
                tx.execute_batch(SCHEMA)?;
            }
            if version < 2 {
                tx.execute_batch(MIGRATION_V2)?;
            }
            if version < 3 {
                tx.execute_batch(MIGRATION_V3)?;
            }
            if version < 4 {
                tx.execute_batch(MIGRATION_V4)?;
            }
            if version < 5 {
                tx.execute_batch(MIGRATION_V5)?;
            }
            if version < 6 {
                tx.execute_batch(MIGRATION_V6)?;
            }
            if version < 7 {
                tx.execute_batch(MIGRATION_V7)?;
            }
            if version < 8 {
                tx.execute_batch(MIGRATION_V8)?;
            }
            if version < 9 {
                tx.execute_batch(MIGRATION_V9)?;
            }
            if version < 10 {
                tx.execute_batch(MIGRATION_V10)?;
            }
            if version < 11 {
                tx.execute_batch(MIGRATION_V11)?;
            }
            if version < 12 {
                tx.execute_batch(MIGRATION_V12)?;
            }
            if version < 13 {
                tx.execute_batch(MIGRATION_V13)?;
            }
            if version < 14 {
                tx.execute_batch(MIGRATION_V14)?;
            }
            if version < 15 {
                tx.execute_batch(MIGRATION_V15)?;
            }
            if version < 16 {
                tx.execute_batch(MIGRATION_V16)?;
            }
            if version < 17 {
                tx.execute_batch(MIGRATION_V17)?;
            }
            if version < 18 {
                tx.execute_batch(MIGRATION_V18)?;
            }
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    pub async fn call<T, F>(&self, operation: F) -> Result<T, AppError>
    where
        F: FnOnce(&mut Connection) -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || {
            let mut conn = conn
                .lock()
                .map_err(|_| AppError::Invalid("database lock poisoned".into()))?;
            operation(&mut conn)
        })
        .await
        .map_err(|error| AppError::Invalid(format!("database task failed: {error}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo;

    fn version_4() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        for script in [SCHEMA, MIGRATION_V2, MIGRATION_V3, MIGRATION_V4] {
            conn.execute_batch(script).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        conn.execute_batch(
            "INSERT INTO alerts(id, isin, kind, params, rearm, armed, created_at)
               VALUES(1, 'X', 'PRICE_ABOVE', '{\"price\":10}', 0, 1, 5);
             INSERT INTO settings(key, value) VALUES('theme', 'dark');
             INSERT INTO market_documents(source, symbol, topic, json, fetched_at)
               VALUES('YAHOO', 'DEMO', 'earnings', '{}', 7);
             INSERT INTO ai_analyses(id, kind, isin, day, created_at, model, text, sources, truncated)
               VALUES(1, 'BRIEF', NULL, '2026-12-01', 9, 'demo', 'Une analyse gardée.', '[]', 0);",
        )
        .unwrap();
        conn
    }

    #[tokio::test]
    async fn upgrades_a_version_4_database_and_opens_it_again() {
        let path = std::env::temp_dir().join(format!("vigie-v4-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        version_4()
            .execute("VACUUM INTO ?1", [path.to_string_lossy()])
            .unwrap();
        for _ in 0..2 {
            let db = Db::open(&path).unwrap();
            db.call(|conn| {
                let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                assert_eq!(version, 18);
                let kept: i64 = conn.query_row(
                    "SELECT (SELECT count(*) FROM alerts) + (SELECT count(*) FROM settings)
                          + (SELECT count(*) FROM market_documents)",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(kept, 3);
                // The old analyses read as they were.
                let analysis: String =
                    conn.query_row("SELECT text FROM ai_analyses", [], |row| row.get(0))?;
                assert_eq!(analysis, "Une analyse gardée.");
                let check: String =
                    conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
                assert_eq!(check, "ok");
                let broken = conn
                    .prepare("PRAGMA foreign_key_check")?
                    .query_map([], |_| Ok(()))?
                    .count();
                assert_eq!(broken, 0);
                Ok(())
            })
            .await
            .unwrap();
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_failed_migration_leaves_the_base_at_its_version() {
        let path = std::env::temp_dir().join(format!("vigie-echec-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            for script in [SCHEMA, MIGRATION_V2, MIGRATION_V3, MIGRATION_V4] {
                conn.execute_batch(script).unwrap();
            }
            conn.pragma_update(None, "user_version", 4).unwrap();
            // A table of the same name makes the migration fail halfway.
            conn.execute_batch("CREATE TABLE macro_events(x)").unwrap();
        }
        assert!(Db::open(&path).is_err());
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 4);
        let added: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'estimate_observations'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(added, 0);
        drop(conn);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn refuses_a_base_of_a_later_version() {
        let conn = version_4();
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(Db::init(conn).is_err());
    }

    #[tokio::test]
    async fn upgrades_a_version_5_database_without_losing_scenarios() {
        let conn = version_4();
        conn.execute_batch(MIGRATION_V5).unwrap();
        conn.execute_batch(
            "INSERT INTO scenario_sets(isin, revision, created_at, horizon, currency, exchange,
               source, symbol, price, price_ts, price_origin)
             VALUES('X', 1, 5, '2027-01-01', 'EUR', 'demo', 'YAHOO', 'DEMO', 10, 5, 'MANUAL')",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 5).unwrap();
        let db = Db::init(conn).unwrap();
        db.call(|conn| {
            let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            assert_eq!(version, 18);
            let kept: i64 = conn.query_row(
                "SELECT (SELECT count(*) FROM scenario_sets) + (SELECT count(*) FROM alerts)",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(kept, 2);
            // A constraint refused inside a transaction leaves nothing of it.
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO conviction_versions(isin, revision, created_at, horizon, thesis,
                   counter, falsifier) VALUES('X', 1, 5, 'h', 't', 'c', 'f')",
                [],
            )?;
            assert!(tx
                .execute(
                    "INSERT INTO conviction_checks(version_id, key, position, text, periods)
                     VALUES(1, 'c1', 0, 'x', 99)",
                    [],
                )
                .is_err());
            drop(tx);
            let left: i64 =
                conn.query_row("SELECT count(*) FROM conviction_versions", [], |row| {
                    row.get(0)
                })?;
            assert_eq!(left, 0);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn creates_the_schema() {
        let db = Db::open_in_memory().unwrap();
        let (tables, version) = db
            .call(|conn| {
                let mut statement = conn
                    .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
                let tables = statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                Ok((tables, version))
            })
            .await
            .unwrap();
        assert_eq!(
            tables,
            [
                "accounts",
                "ai_analyses",
                "ai_usage",
                "alert_log",
                "alerts",
                "allocation_targets",
                "app_errors",
                "bank_balances",
                "bank_categories",
                "bank_operations",
                "broker_positions",
                "candle_fetch",
                "candles",
                "chart_choice",
                "chart_sources",
                "connections",
                "conviction_checks",
                "conviction_reviews",
                "conviction_versions",
                "estimate_observations",
                "file_imports",
                "fund_components",
                "fund_equivalents_user",
                "fund_snapshots",
                "guidance_observations",
                "ins_contracts",
                "ins_lines",
                "ins_movements",
                "ins_operations",
                "ins_statements",
                "instrument_aliases",
                "instrument_tags",
                "instruments",
                "lev_accounts",
                "lev_balances",
                "lev_candles",
                "lev_crises",
                "lev_defence",
                "lev_instruments",
                "lev_limits",
                "lev_market_rules",
                "lev_operations",
                "lev_positions",
                "lev_prices",
                "local_watchlist",
                "macro_events",
                "macro_observations",
                "market_daily_close",
                "market_documents",
                "news_feeds",
                "reported_observations",
                "scenario_cases",
                "scenario_sets",
                "settings",
                "source_status",
                "tr_daily_close",
                "tr_documents",
                "transactions",
                "watchlist",
            ]
        );
        assert_eq!(version, 18);
    }

    #[tokio::test]
    async fn upgrades_a_version_3_database_without_losing_alerts() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(MIGRATION_V2).unwrap();
        conn.execute_batch(MIGRATION_V3).unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
        conn.execute_batch(
            "INSERT INTO alerts(id, isin, direction, price, created_at, triggered_at)
             VALUES(1, 'X', 'ABOVE', 64.5, 10, NULL), (2, 'Y', 'BELOW', 52.0, 20, 30)",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let (version, alerts, waiting) = db
            .call(|conn| {
                let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                let mut statement = conn.prepare(
                    "SELECT concat_ws(' ', id, isin, kind, json_extract(params, '$.price'),
                            rearm, armed, created_at, ifnull(last_triggered_at, '-'))
                     FROM alerts ORDER BY id",
                )?;
                let alerts = statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((version, alerts, repo::alerts_of(conn, Some("X"))?))
            })
            .await
            .unwrap();
        assert_eq!(version, 18);
        assert_eq!(
            alerts,
            [
                "1 X PRICE_ABOVE 64.5 0 1 10 -",
                "2 Y PRICE_BELOW 52.0 0 0 20 30"
            ]
        );
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].kind, "PRICE_ABOVE");
        assert!(waiting[0].armed && !waiting[0].rearm);
        // And it still triggers.
        let live = crate::sync::LivePrice {
            price: 65.0,
            previous_close: 64.0,
            day: None,
        };
        let triggered = crate::alerts::check_price(&db, "X", live, 40)
            .await
            .unwrap();
        assert_eq!(triggered[0].message, "Le cours a dépassé 64,50 €");
    }

    #[tokio::test]
    async fn upgrades_a_version_2_database_without_reading_the_sheets_again() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(MIGRATION_V2).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute(
            "INSERT INTO instruments(isin, name, kind, updated_at) VALUES('FR0000120271', 'Total', 'STOCK', 1790000000)",
            [],
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let updated_at = db
            .call(|conn| {
                repo::app_error_insert(conn, 10, "GOOGLE_NEWS", "rss", "HTTP 429")?;
                Ok(
                    conn.query_row("SELECT updated_at FROM instruments", [], |row| {
                        row.get::<_, i64>(0)
                    })?,
                )
            })
            .await
            .unwrap();
        assert_eq!(updated_at, 1_790_000_000);
    }

    #[tokio::test]
    async fn upgrades_a_version_1_database_without_losing_rows() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO app_errors(ts, source, topic, message) VALUES(10, 'APP', 'test', 'kept')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO instruments(isin, name, kind, updated_at) VALUES('FR0000120271', 'Total', 'STOCK', 1790000000)",
            [],
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let (version, errors, updated_at, tables) = db
            .call(|conn| {
                let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                let errors = repo::app_errors_recent(conn, 10)?;
                let updated_at: i64 =
                    conn.query_row("SELECT updated_at FROM instruments", [], |row| row.get(0))?;
                let tables: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'",
                    [],
                    |row| row.get(0),
                )?;
                Ok((version, errors, updated_at, tables))
            })
            .await
            .unwrap();
        assert_eq!(version, 18);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "kept");
        assert_eq!(updated_at, 1);
        assert_eq!(tables, 59);
    }

    // ---- Version 9 (PLAN-7 § 3) ----

    /// The frozen version 8 base of the photograph: full schema and invented data.
    const FROZEN_V8: &str = include_str!("../../tests/photographie/base_v8.sql");

    fn frozen_v8() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(FROZEN_V8).unwrap();
        conn
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn upgrades_the_frozen_version_8_base_and_opens_it_again() {
        let path = std::env::temp_dir().join(format!("vigie-v8-{}.db", std::process::id()));
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        frozen_v8()
            .execute("VACUUM INTO ?1", [path.to_string_lossy()])
            .unwrap();
        let before = {
            let conn = Connection::open(&path).unwrap();
            [
                count(&conn, "SELECT count(*) FROM accounts"),
                count(&conn, "SELECT count(*) FROM transactions"),
                count(&conn, "SELECT count(*) FROM tr_positions"),
            ]
        };
        for round in 0..2 {
            let db = Db::open(&path).unwrap();
            let conn = db.0.lock().unwrap();
            assert_eq!(count(&conn, "PRAGMA user_version"), 18, "round {round}");
            assert_eq!(
                before,
                [
                    count(&conn, "SELECT count(*) FROM accounts"),
                    count(&conn, "SELECT count(*) FROM transactions"),
                    count(&conn, "SELECT count(*) FROM broker_positions"),
                ]
            );
            // The one connection that has always existed.
            let connection: (String, String, String, String) = conn
                .query_row(
                    "SELECT id, broker, label, environment FROM connections",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                connection,
                (
                    "tr".to_owned(),
                    "TRADE_REPUBLIC".to_owned(),
                    "Trade Republic".to_owned(),
                    "LIVE".to_owned()
                )
            );
            assert_eq!(count(&conn, "SELECT count(*) FROM connections"), 1);
            // Every account belongs to an existing connection, as a family of cash accounts.
            assert_eq!(
                count(
                    &conn,
                    "SELECT count(*) FROM accounts a
                     WHERE a.connection_id = 'tr' AND a.family = 'CASH' AND a.currency = 'EUR'
                       AND a.external_id = a.id
                       AND a.connection_id IN (SELECT id FROM connections)"
                ),
                3
            );
            assert_eq!(
                count(
                    &conn,
                    "SELECT count(*) FROM transactions t
                     WHERE t.connection_id IN (SELECT id FROM connections)"
                ),
                before[1]
            );
            // The two distinct meanings of the transfers (D6).
            let flows = |broker_type: &str| -> Vec<String> {
                let mut statement = conn
                    .prepare("SELECT DISTINCT flow FROM transactions WHERE broker_type = ?1")
                    .unwrap();
                let found = statement
                    .query_map([broker_type], |row| row.get::<_, String>(0))
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                found
            };
            assert_eq!(flows("TRANSFER_IN"), ["PEA_DEPOSIT"]);
            assert_eq!(flows("TRANSFER_INBOUND"), ["DEPOSIT"]);
            assert_eq!(flows("FREE_RECEIPT"), ["SHARES_IN"]);
            assert_eq!(flows("INTEREST_PAYMENT"), ["INTEREST"]);
            assert_eq!(flows("NEW_TYPE_TEST"), ["OTHER"]);
            assert_eq!(flows("BUY"), ["NONE"]);
            // The crypto-currencies are tied to their symbol.
            assert_eq!(
                count(
                    &conn,
                    "SELECT count(*) FROM instrument_aliases
                     WHERE broker = 'TRADE_REPUBLIC' AND code IN ('CNA', 'CNB')"
                ),
                2
            );
            let broken = conn
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .query_map([], |_| Ok(()))
                .unwrap()
                .count();
            assert_eq!(broken, 0);
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[test]
    fn a_new_installation_has_the_trade_republic_connection_alone() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM connections"), 1);
        assert_eq!(
            count(&conn, "SELECT count(*) FROM connections WHERE id = 'tr'"),
            1
        );
        assert_eq!(count(&conn, "SELECT count(*) FROM accounts"), 0);
    }

    #[test]
    fn keeps_the_errors_and_accepts_the_source_of_a_new_broker() {
        let conn = frozen_v8();
        conn.execute_batch(
            "INSERT INTO app_errors(ts, source, topic, message) VALUES
               (10, 'TRADE_REPUBLIC', 'ticker', 'un'), (20, 'ECB', 'rates', 'deux');",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let conn = db.0.lock().unwrap();
        let kept: Vec<(i64, String, String, String)> = conn
            .prepare("SELECT ts, source, topic, message FROM app_errors ORDER BY id")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            kept,
            [
                (10, "TRADE_REPUBLIC".into(), "ticker".into(), "un".into()),
                (20, "ECB".into(), "rates".into(), "deux".into())
            ]
        );
        // The sources are validated in Rust: a broker added later needs no migration (D4).
        conn.execute(
            "INSERT INTO app_errors(ts, source, topic, message) VALUES(30, 'IG', 'login', 'x')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn a_flow_outside_the_list_rolls_the_whole_migration_back() {
        let mut conn = frozen_v8();
        let broken = MIGRATION_V9.replace("ELSE 'OTHER' END", "ELSE 'NOT_A_FLOW' END");
        assert_ne!(broken, MIGRATION_V9);
        let tx = conn.transaction().unwrap();
        assert!(tx.execute_batch(&broken).is_err());
        drop(tx);
        // Nothing of version 9 is left, and the data are as they were.
        assert_eq!(count(&conn, "PRAGMA user_version"), 8);
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM sqlite_master WHERE name = 'connections'"
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM pragma_table_info('transactions')
                 WHERE name IN ('broker_type', 'flow', 'connection_id')"
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM sqlite_master WHERE name = 'tr_positions'"
            ),
            1
        );
    }

    #[test]
    fn refuses_a_version_19_base() {
        let conn = frozen_v8();
        conn.pragma_update(None, "user_version", 19).unwrap();
        assert!(Db::init(conn).is_err());
    }

    /// The structure and the number of rows of every table of a base, by name.
    fn snapshot(conn: &Connection) -> std::collections::BTreeMap<String, (String, i64)> {
        let mut statement = conn
            .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        let tables: Vec<(String, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        tables
            .into_iter()
            .map(|(name, sql)| {
                let rows = count(conn, &format!("SELECT count(*) FROM \"{name}\""));
                (name, (sql, rows))
            })
            .collect()
    }

    const LEVERAGED_TABLES: [&str; 6] = [
        "lev_accounts",
        "lev_balances",
        "lev_instruments",
        "lev_operations",
        "lev_positions",
        "lev_prices",
    ];

    #[test]
    fn version_10_only_adds_its_tables() {
        // The base as version 9 leaves it, then version 10 (PLAN-9 § 3).
        let mut conn = frozen_v8();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V9).unwrap();
        tx.commit().unwrap();
        let before = snapshot(&conn);
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V10).unwrap();
        tx.commit().unwrap();
        let after = snapshot(&conn);
        // Every table that existed has the same structure and the same rows.
        for (name, kept) in &before {
            assert_eq!(after.get(name), Some(kept), "{name} changed");
        }
        // The new ones are exactly the six, and empty.
        let added: Vec<&String> = after
            .keys()
            .filter(|name| !before.contains_key(*name))
            .collect();
        assert_eq!(added, LEVERAGED_TABLES);
        for name in LEVERAGED_TABLES {
            assert_eq!(after[name].1, 0, "{name}");
        }
    }

    #[test]
    fn a_leveraged_account_and_its_figures_are_stored() {
        let mut conn = frozen_v8();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V9).unwrap();
        tx.execute_batch(MIGRATION_V10).unwrap();
        tx.commit().unwrap();
        conn.execute_batch(
            "INSERT INTO lev_accounts VALUES('ig:AAAAA', 'ig', 'AAAAA', 'SPREADBET', 'Spread bet', 'EUR');
             INSERT INTO lev_balances VALUES('ig:AAAAA', 1000, 10000, 1250.5, -180.25, 8569.25);
             INSERT INTO lev_instruments VALUES('XX.D.FICTIF.A.IP', 'Marché fictif A', 'INDICES', 'EUR', 1000);
             INSERT INTO lev_positions VALUES('ig:AAAAA', 'D1', 'XX.D.FICTIF.A.IP', 'BUY', 2, 7500, 'EUR', 1, 900);
             INSERT INTO lev_prices VALUES('XX.D.FICTIF.A.IP', 7600, 7601, 'TRADEABLE', 1000);
             INSERT INTO lev_operations VALUES('ig:AAAAA:R1', 'ig:AAAAA', 900, 'DEAL', 'NONE',
               'Marché fictif A', 'XX.D.FICTIF.A.IP', 5, 7480, 7505.1, 125.5, 'EUR', '{}');",
        )
        .unwrap();
        // What the tables refuse: an unknown kind, a direction other than BUY or SELL, a position
        // on a market or an account nobody knows, a flow outside the list.
        for refused in [
            "INSERT INTO lev_accounts VALUES('x', 'ig', 'X', 'PEA', 'x', 'EUR')",
            "INSERT INTO lev_positions VALUES('ig:AAAAA', 'D2', 'XX.D.FICTIF.A.IP', 'LONG', 1, 1, 'EUR', 1, 1)",
            "INSERT INTO lev_positions VALUES('ig:AAAAA', 'D3', 'INCONNU', 'BUY', 1, 1, 'EUR', 1, 1)",
            "INSERT INTO lev_positions VALUES('ig:ZZZZZ', 'D4', 'XX.D.FICTIF.A.IP', 'BUY', 1, 1, 'EUR', 1, 1)",
            "INSERT INTO lev_operations VALUES('o', 'ig:AAAAA', 1, 'DEAL', 'BAD', NULL, NULL, NULL, NULL, NULL, 0, NULL, '{}')",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
        // A second account with the same number at the same connection is refused.
        assert!(conn
            .execute(
                "INSERT INTO lev_accounts VALUES('ig:AAAAA2', 'ig', 'AAAAA', 'CFD', 'x', 'EUR')",
                []
            )
            .is_err());
    }

    #[test]
    fn a_failing_version_10_leaves_the_base_at_version_9() {
        let mut conn = frozen_v8();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V9).unwrap();
        tx.pragma_update(None, "user_version", 9).unwrap();
        tx.commit().unwrap();
        let broken = format!("{MIGRATION_V10}\nCREATE TABLE lev_accounts(id TEXT);");
        let tx = conn.transaction().unwrap();
        assert!(tx.execute_batch(&broken).is_err());
        drop(tx);
        assert_eq!(count(&conn, "PRAGMA user_version"), 9);
        for name in LEVERAGED_TABLES {
            assert_eq!(
                count(
                    &conn,
                    &format!("SELECT count(*) FROM sqlite_master WHERE name = '{name}'")
                ),
                0,
                "{name}"
            );
        }
    }

    #[test]
    fn version_12_keeps_the_positions_and_adds_empty_columns() {
        let conn = version_10();
        conn.execute_batch(
            "INSERT INTO lev_accounts VALUES('ig:A', 'ig', 'A', 'CFD', 'x', 'EUR');
             INSERT INTO lev_instruments VALUES('E', 'M', NULL, 'EUR', 1);
             INSERT INTO lev_positions VALUES('ig:A', 'D1', 'E', 'BUY', 2, 100, 'EUR', 1, 5);
             INSERT INTO lev_prices VALUES('E', 101, 102, 'TRADEABLE', 6);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let conn = db.0.lock().unwrap();
        assert_eq!(count(&conn, "PRAGMA user_version"), 18);
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM lev_positions
                 WHERE size = 2 AND stop_level IS NULL AND limit_level IS NULL"
            ),
            1
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM lev_prices WHERE day_change IS NULL"
            ),
            1
        );
        assert_eq!(count(&conn, "SELECT count(*) FROM lev_candles"), 0);
    }

    /// The base of Vigie 0.14.8: versions 17 and 18 add three empty tables, and changes no other.
    #[test]
    fn versions_17_and_18_only_add_the_tables_of_the_bank() {
        let conn = version_10();
        for script in [
            MIGRATION_V11,
            MIGRATION_V12,
            MIGRATION_V13,
            MIGRATION_V14,
            MIGRATION_V15,
            MIGRATION_V16,
        ] {
            conn.execute_batch(script).unwrap();
        }
        conn.pragma_update(None, "user_version", 16).unwrap();
        let before = snapshot(&conn);
        let db = Db::init(conn).unwrap();
        let conn = db.0.lock().unwrap();
        let mut after = snapshot(&conn);
        for name in ["bank_balances", "bank_categories", "bank_operations"] {
            assert_eq!(after.remove(name).map(|(_, rows)| rows), Some(0), "{name}");
        }
        assert_eq!(after, before);
    }

    /// A base as version 10 leaves it.
    fn version_10() -> Connection {
        let mut conn = frozen_v8();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V9).unwrap();
        tx.execute_batch(MIGRATION_V10).unwrap();
        tx.pragma_update(None, "user_version", 10).unwrap();
        tx.commit().unwrap();
        conn
    }

    #[test]
    fn version_11_adds_its_tables_and_keeps_every_row() {
        let conn = version_10();
        conn.execute_batch(
            "INSERT INTO allocation_targets VALUES('PEA', 'kind', 3, 'Actions', 4000, 7);
             INSERT INTO allocation_targets VALUES('PEA', 'kind', 3, 'ETF', 6000, 7);",
        )
        .unwrap();
        let before = snapshot(&conn);
        let targets = before["allocation_targets"].1;
        let db = Db::init(conn).unwrap();
        let conn = db.0.lock().unwrap();
        let after = snapshot(&conn);
        for (name, kept) in &before {
            if name == "allocation_targets" {
                assert_eq!(after[name].1, targets);
            } else if ["ai_analyses", "lev_positions", "lev_prices"].contains(&name.as_str()) {
                // Version 12 adds columns to the last two.
                assert_eq!(after[name].1, kept.1);
            } else {
                assert_eq!(after.get(name), Some(kept), "{name} changed");
            }
        }
        let added: Vec<&String> = after
            .keys()
            .filter(|name| !before.contains_key(*name))
            .collect();
        assert_eq!(
            added,
            [
                "bank_balances",
                "bank_categories",
                "bank_operations",
                "file_imports",
                "ins_contracts",
                "ins_lines",
                "ins_movements",
                "ins_operations",
                "ins_statements",
                "lev_candles",
                "lev_crises",
                "lev_defence",
                "lev_limits",
                "lev_market_rules",
                "local_watchlist",
                "market_daily_close"
            ]
        );
        // The targets are those of Trade Republic, as they were.
        let saved = choices::target_get(&conn, "tr", "PEA", "kind")
            .unwrap()
            .unwrap();
        assert_eq!((saved.revision, saved.saved_at), (3, 7));
        assert_eq!(saved.rows[0].pct, 60.0);
        assert!(choices::target_get(&conn, "xtb", "PEA", "kind")
            .unwrap()
            .is_none());
    }

    /// Everything the calculations read of the accounts `whose` names, in words.
    fn personal_reads(conn: &Connection, whose: &repo::Whose) -> Vec<String> {
        let filter = repo::TransactionFilter {
            kind: "ALL".into(),
            ..Default::default()
        };
        let held = repo::held(conn, whose).unwrap();
        let isins: std::collections::BTreeSet<&str> =
            held.iter().map(|row| row.isin.as_str()).collect();
        let histories: Vec<_> = isins
            .into_iter()
            .map(|isin| repo::history(conn, whose, isin).unwrap())
            .collect();
        vec![
            format!("{held:?}"),
            format!("{histories:?}"),
            format!("{:?}", repo::movements(conn, whose).unwrap()),
            format!("{:?}", repo::charges(conn, whose).unwrap()),
            format!("{:?}", repo::gifts(conn, whose).unwrap()),
            format!("{:?}", repo::withheld(conn, whose).unwrap()),
            format!("{:?}", repo::tax_operations(conn, whose).unwrap()),
            format!(
                "{:?}",
                repo::transactions_filtered(conn, whose, &filter, 500).unwrap()
            ),
        ]
    }

    #[test]
    fn the_accounts_of_a_broker_stay_out_of_the_reads_of_another() {
        let db = Db::init(frozen_v8()).unwrap();
        let conn = db.0.lock().unwrap();
        let (tr, xtb) = (repo::Whose::of("tr"), repo::Whose::of("xtb"));
        let before = personal_reads(&conn, &tr);
        // Alone, Trade Republic is everything.
        assert_eq!(before, personal_reads(&conn, &repo::Whose::Every));
        let isin = repo::held(&conn, &tr).unwrap()[0].isin.clone();
        // The same instrument at another broker, with an operation of each kind that is read.
        conn.execute_batch(&format!(
            "INSERT INTO connections(id, broker, label, environment) VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
               VALUES('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
               VALUES('xtb:1', '{isin}', 7, 1, 'xtb');
             INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, isin, shares, price,
                                      amount, fee, tax, raw, connection_id) VALUES
               ('xtb:1:a', 'xtb:1', 100, 'BUY', 'BUY', 'NONE', '{isin}', 8, 10, 80, 1, 0, '{{}}', 'xtb'),
               ('xtb:1:b', 'xtb:1', 200, 'SELL', 'SELL', 'NONE', '{isin}', 1, 12, 12, 1, 2, '{{}}', 'xtb'),
               ('xtb:1:c', 'xtb:1', 300, 'DIVIDEND', 'DIV', 'NONE', '{isin}', 7, NULL, 3, 0, 1, '{{}}', 'xtb'),
               ('xtb:1:d', 'xtb:1', 400, 'IGNORE', 'GIFT', 'SHARES_IN', '{isin}', 1, NULL, 0, 0, 0, '{{}}', 'xtb');"
        ))
        .unwrap();
        assert_eq!(personal_reads(&conn, &tr), before);
        let other = personal_reads(&conn, &xtb);
        let every = personal_reads(&conn, &repo::Whose::Every);
        for ((of_tr, of_xtb), of_all) in before.iter().zip(&other).zip(&every) {
            assert_ne!(of_all, of_tr);
            assert_ne!(of_all, of_xtb);
            assert_ne!(of_xtb, "[]");
        }
        assert_eq!(repo::movements(&conn, &xtb).unwrap().len(), 4);
        // An unknown connection has nothing, rather than everything.
        assert!(repo::held(&conn, &repo::Whose::of("zzz"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn each_broker_has_its_own_watch_list() {
        let db = Db::init(frozen_v8()).unwrap();
        let mut conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO connections(id, broker, label, environment) VALUES('xtb', 'XTB', 'XTB', 'LIVE')",
            [],
        )
        .unwrap();
        let (tr, xtb) = (repo::Whose::of("tr"), repo::Whose::of("xtb"));
        repo::watchlist_replace(&mut conn, &["A".into(), "B".into()]).unwrap();
        for isin in ["C", "B", "C"] {
            repo::local_watch_add(&conn, &xtb, isin).unwrap();
        }
        assert_eq!(repo::watched(&conn, &tr).unwrap(), ["A", "B"]);
        assert_eq!(repo::watched(&conn, &xtb).unwrap(), ["C", "B"]);
        assert_eq!(
            repo::watched(&conn, &repo::Whose::Every).unwrap(),
            ["A", "B", "C"]
        );
        // The prices of both lists are followed.
        assert!(repo::tracked_isins(&conn)
            .unwrap()
            .contains(&"C".to_owned()));
        // A new reading of the list of Trade Republic leaves the other alone.
        repo::watchlist_replace(&mut conn, &[]).unwrap();
        repo::local_watch_remove(&conn, &xtb, "C").unwrap();
        assert_eq!(repo::watched(&conn, &xtb).unwrap(), ["B"]);
        // A connection that does not exist keeps nothing.
        repo::local_watch_add(&conn, &repo::Whose::of("zzz"), "D").unwrap();
        assert!(repo::watched(&conn, &repo::Whose::of("zzz"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_failing_version_11_leaves_the_base_at_version_10() {
        let mut conn = version_10();
        let before = snapshot(&conn);
        let broken = format!("{MIGRATION_V11}\nCREATE TABLE file_imports(id TEXT);");
        let tx = conn.transaction().unwrap();
        assert!(tx.execute_batch(&broken).is_err());
        drop(tx);
        assert_eq!(count(&conn, "PRAGMA user_version"), 10);
        assert_eq!(snapshot(&conn), before);
    }

    #[test]
    fn version_13_only_adds_the_tables_of_the_insurance() {
        let mut conn = version_10();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V11).unwrap();
        tx.execute_batch(MIGRATION_V12).unwrap();
        tx.commit().unwrap();
        let before = snapshot(&conn);
        let tx = conn.transaction().unwrap();
        // A migration that fails leaves the base as it was.
        assert!(tx
            .execute_batch(&format!("{MIGRATION_V13}\nCREATE TABLE accounts(id TEXT);"))
            .is_err());
        drop(tx);
        assert_eq!(snapshot(&conn), before);
        conn.execute_batch(MIGRATION_V13).unwrap();
        let after = snapshot(&conn);
        for (name, kept) in &before {
            assert_eq!(after.get(name), Some(kept), "{name} changed");
        }
        let added: Vec<&String> = after
            .keys()
            .filter(|name| !before.contains_key(*name))
            .collect();
        assert_eq!(added, ["ins_contracts", "ins_lines", "ins_statements"]);
    }

    /// The types of the samples of the repository and of the table of correspondences.
    fn types_seen() -> std::collections::BTreeSet<String> {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
        let mut types = std::collections::BTreeSet::new();
        let csv = std::fs::read_to_string(docs.join("tr-samples/export.csv")).unwrap();
        let mut reader = csv::Reader::from_reader(csv.trim_start_matches('\u{feff}').as_bytes());
        let column = reader
            .headers()
            .unwrap()
            .iter()
            .position(|name| name == "type")
            .unwrap();
        for record in reader.records() {
            types.insert(record.unwrap()[column].to_owned());
        }
        let timeline: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(docs.join("tr-samples/timelineTransactions.json")).unwrap(),
        )
        .unwrap();
        for item in timeline["items"].as_array().unwrap() {
            types.insert(item["eventType"].as_str().unwrap().to_owned());
        }
        let table = std::fs::read_to_string(docs.join("tr-correspondances.md")).unwrap();
        for line in table.lines().filter(|line| line.starts_with("| `")) {
            let cell = line.trim_start_matches("| `");
            let name = cell.split('`').next().unwrap();
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                types.insert(name.to_owned());
            }
        }
        types
    }

    #[test]
    fn every_type_seen_gets_the_flow_the_code_gives_it() {
        use crate::broker::trade_republic::{classify, flow_of};
        use crate::domain::classify::Flow;
        let types = types_seen();
        // The types of the table of correspondences and of the export are all there.
        for expected in [
            "BUY",
            "FREE_RECEIPT",
            "TRANSFER_IN",
            "INTEREST_PAYMENT",
            "GIFT",
        ] {
            assert!(types.contains(expected), "{expected}");
        }
        let conn = frozen_v8();
        conn.execute("DELETE FROM transactions", []).unwrap();
        for (index, broker_type) in types.iter().enumerate() {
            conn.execute(
                "INSERT INTO transactions(id, account_id, ts, kind, tr_type, amount, raw)
                 VALUES(?1, 'CRYPTO', 1, 'IGNORE', ?2, 1, '{}')",
                rusqlite::params![format!("t{index}"), broker_type],
            )
            .unwrap();
        }
        let db = Db::init(conn).unwrap();
        let conn = db.0.lock().unwrap();
        for broker_type in &types {
            let flow: String = conn
                .query_row(
                    "SELECT flow FROM transactions WHERE broker_type = ?1",
                    [broker_type],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(flow, flow_of(broker_type).as_str(), "{broker_type}");
            // A type the calculations know never falls into `OTHER`. The ones that `classify`
            // does not know (those of the timeline, not kept as a source) do.
            assert_eq!(
                classify(broker_type).is_some(),
                flow_of(broker_type) != Flow::Other,
                "{broker_type}"
            );
        }
    }

    #[test]
    fn the_flows_the_queries_name_are_those_of_the_code() {
        use crate::domain::classify::Flow;
        // The queries write these values as text: one of them out of step would silently
        // select nothing.
        assert_eq!(Flow::SharesIn.as_str(), "SHARES_IN");
        assert_eq!(Flow::Interest.as_str(), "INTEREST");
        for flow in Flow::ALL {
            assert_eq!(Flow::of(flow.as_str()), Some(flow));
        }
        assert_eq!(Flow::of("PEA-DEPOSIT"), None);
    }

    /// An account of a broker that is not a cash account (PLAN-7 D7): none of what Vigie
    /// computes may read it, whatever it holds.
    #[tokio::test]
    async fn a_leveraged_account_is_read_by_no_calculation() {
        use crate::broker::model::BrokerOperation;
        use crate::domain::classify::Kind;
        const ISIN: &str = "FR0000120271";
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            repo::account_upsert(conn, "CASHACC", "CTO", "CTO")?;
            repo::account_upsert(conn, "LEVACC", "CTO", "Levier")?;
            conn.execute(
                "UPDATE accounts SET family = 'LEVERAGED' WHERE id = 'LEVACC'",
                [],
            )?;
            repo::instrument_seed(conn, ISIN, "Alpha", "STOCK")?;
            let mut operations = Vec::new();
            for account in ["CASHACC", "LEVACC"] {
                let sample = |id: &str, kind, broker_type: &str| BrokerOperation {
                    quantity: Some(1.0),
                    amount: 100.0,
                    fee: 1.0,
                    tax: 2.0,
                    ..BrokerOperation::sample(
                        &format!("{account}-{id}"),
                        account,
                        100,
                        kind,
                        broker_type,
                    )
                    .on(Some(ISIN))
                };
                operations.push(sample("buy", Kind::Buy, "BUY"));
                operations.push(sample("div", Kind::Dividend, "DIVIDEND"));
                operations.push(sample("gift", Kind::Buy, "FREE_RECEIPT"));
                operations.push(sample("int", Kind::Ignore, "INTEREST_PAYMENT"));
                repo::positions_replace(
                    conn,
                    &[account.into()],
                    &[(account.into(), ISIN.into(), 3.0)],
                    1,
                )?;
            }
            repo::transactions_upsert(conn, &operations)
        })
        .await
        .unwrap();
        let (movements, history, held, charges, gifts, withheld, tax, listed) = db
            .call(|conn| {
                let filter = repo::TransactionFilter {
                    kind: "ALL".into(),
                    ..Default::default()
                };
                Ok((
                    repo::movements(conn, &repo::Whose::Every)?.len(),
                    repo::history(conn, &repo::Whose::Every, ISIN)?.len(),
                    repo::held(conn, &repo::Whose::Every)?,
                    repo::charges(conn, &repo::Whose::Every)?.len(),
                    repo::gifts(conn, &repo::Whose::Every)?.len(),
                    repo::withheld(conn, &repo::Whose::Every)?.len(),
                    repo::tax_operations(conn, &repo::Whose::Every)?.len(),
                    repo::transactions_filtered(conn, &repo::Whose::Every, &filter, 50)?.len(),
                ))
            })
            .await
            .unwrap();
        // The cash account alone: a purchase, a dividend and shares received; its four
        // operations for the charges, the tax estimate and the assistant; one gift; the tax
        // withheld on its dividend.
        assert_eq!(movements, 3);
        assert_eq!(history, 3);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].account_id, "CASHACC");
        assert_eq!(charges, 4);
        assert_eq!(gifts, 1);
        assert_eq!(withheld, 1);
        assert_eq!(tax, 4);
        assert_eq!(listed, 4);
    }

    #[test]
    fn the_flows_of_the_code_are_those_the_table_accepts() {
        use crate::domain::classify::Flow;
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO accounts(id, kind, label) VALUES('a', 'PEA', 'x')",
            [],
        )
        .unwrap();
        for flow in Flow::ALL {
            conn.execute(
                "INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, amount, raw)
                 VALUES(?1, 'a', 1, 'IGNORE', 'X', ?1, 1, '{}')",
                [flow.as_str()],
            )
            .unwrap_or_else(|error| panic!("{flow:?}: {error}"));
        }
    }
}
