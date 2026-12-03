pub mod repo;

use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use crate::error::AppError;

const SCHEMA: &str = include_str!("schema.sql");
const MIGRATION_V2: &str = include_str!("migrate_v2.sql");
const MIGRATION_V3: &str = include_str!("migrate_v3.sql");
const MIGRATION_V4: &str = include_str!("migrate_v4.sql");
const SCHEMA_VERSION: i64 = 4;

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
                "app_errors",
                "candle_fetch",
                "candles",
                "chart_choice",
                "chart_sources",
                "instrument_tags",
                "instruments",
                "market_documents",
                "news_feeds",
                "settings",
                "tr_daily_close",
                "tr_documents",
                "tr_positions",
                "transactions",
                "watchlist",
            ]
        );
        assert_eq!(version, 4);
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
        assert_eq!(version, 4);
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
            last: 65.0,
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
        assert_eq!(version, 4);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "kept");
        assert_eq!(updated_at, 1);
        assert_eq!(tables, 20);
    }
}
