pub mod expectations;
pub mod funds;
pub mod goals;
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
const SCHEMA_VERSION: i64 = 8;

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
            return Err(AppError::Invalid(format!(
                "La base de données vient d'une version plus récente de Vigie (version {version})."
            )));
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
                assert_eq!(version, 8);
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
            assert_eq!(version, 8);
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
                "candle_fetch",
                "candles",
                "chart_choice",
                "chart_sources",
                "conviction_checks",
                "conviction_reviews",
                "conviction_versions",
                "estimate_observations",
                "fund_components",
                "fund_equivalents_user",
                "fund_snapshots",
                "goal_revisions",
                "goals",
                "guidance_observations",
                "instrument_tags",
                "instruments",
                "macro_events",
                "macro_observations",
                "market_documents",
                "news_feeds",
                "reported_observations",
                "scenario_cases",
                "scenario_sets",
                "settings",
                "source_status",
                "tr_daily_close",
                "tr_documents",
                "tr_positions",
                "transactions",
                "watchlist",
            ]
        );
        assert_eq!(version, 8);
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
        assert_eq!(version, 8);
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
        assert_eq!(version, 8);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "kept");
        assert_eq!(updated_at, 1);
        assert_eq!(tables, 37);
    }
}
