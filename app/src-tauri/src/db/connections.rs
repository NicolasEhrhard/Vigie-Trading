//! The connections: one instance of a broker each (PLAN-7 D3).

use rusqlite::Connection;

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionRow {
    pub id: String,
    /// A code of the catalogue.
    pub broker: String,
    pub label: String,
    /// `LIVE` or `DEMO`.
    pub environment: String,
    pub colour: Option<String>,
    pub created_at: Option<i64>,
    pub last_sync_at: Option<i64>,
    pub data_as_of: Option<i64>,
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConnectionRow> {
    Ok(ConnectionRow {
        id: row.get(0)?,
        broker: row.get(1)?,
        label: row.get(2)?,
        environment: row.get(3)?,
        colour: row.get(4)?,
        created_at: row.get(5)?,
        last_sync_at: row.get(6)?,
        data_as_of: row.get(7)?,
    })
}

const COLUMNS: &str =
    "id, broker, label, environment, colour, created_at, last_sync_at, data_as_of";

/// Every connection, the oldest first.
pub fn list(conn: &Connection) -> Result<Vec<ConnectionRow>, AppError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM connections ORDER BY created_at IS NULL, created_at, id"
    ))?;
    let rows = statement
        .query_map([], row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Creates the connection of a broker the first time the person connects it, or tells which
/// environment it reads. Returns whether the environment changed: the accounts it holds are then
/// those of another environment (the caller forgets them). One connection per broker (PLAN-8 D8).
pub fn ensure(
    conn: &Connection,
    id: &str,
    broker: &str,
    label: &str,
    environment: &str,
    now: i64,
) -> Result<bool, AppError> {
    let known: Option<String> = rusqlite::OptionalExtension::optional(conn.query_row(
        "SELECT environment FROM connections WHERE id = ?1",
        [id],
        |row| row.get(0),
    ))?;
    match known {
        None => {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, broker, label, environment, now],
            )?;
            Ok(false)
        }
        Some(current) if current == environment => Ok(false),
        Some(_) => {
            conn.execute(
                "UPDATE connections SET environment = ?2, last_sync_at = NULL, data_as_of = NULL
                 WHERE id = ?1",
                rusqlite::params![id, environment],
            )?;
            Ok(true)
        }
    }
}

/// A synchronisation of the connection just read what the broker says. `last_sync_at` is when,
/// `data_as_of` the moment the data describe (the same, for a connector that reads live).
pub fn mark_synced(conn: &Connection, id: &str, now: i64) -> Result<(), AppError> {
    let changed = conn.execute(
        "UPDATE connections SET last_sync_at = ?2, data_as_of = ?2 WHERE id = ?1",
        rusqlite::params![id, now],
    )?;
    if changed == 0 {
        return Err(AppError::Invalid(format!("Connexion inconnue : {id}")));
    }
    Ok(())
}

/// The setting that says when a connection was last read whole, followed by its id.
const WHOLE_READ: &str = "connexion.lue.";

/// Everything of the connection was just read without a failure: the failures before are over.
pub fn mark_whole(conn: &Connection, id: &str, now: i64) -> Result<(), AppError> {
    super::repo::setting_set(conn, &format!("{WHOLE_READ}{id}"), &now.to_string())
}

/// When the connection was last read whole.
pub fn whole_at(conn: &Connection, id: &str) -> Result<Option<i64>, AppError> {
    let kept = super::repo::setting_get(conn, &format!("{WHOLE_READ}{id}"))?;
    Ok(kept.and_then(|at| at.parse().ok()))
}

/// The data of a connection are as of `now`, without it having been read whole: its prices were
/// refreshed. `last_sync_at` stays the time of the last complete read.
pub fn mark_data_as_of(conn: &Connection, id: &str, now: i64) -> Result<(), AppError> {
    conn.execute(
        "UPDATE connections SET data_as_of = ?2 WHERE id = ?1",
        rusqlite::params![id, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn a_new_base_has_the_connection_of_trade_republic() {
        let db = Db::open_in_memory().unwrap();
        let rows = db.call(|conn| list(conn)).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "tr");
        assert_eq!(rows[0].broker, crate::broker::catalogue::TRADE_REPUBLIC);
        assert_eq!(rows[0].environment, "LIVE");
        assert_eq!(rows[0].last_sync_at, None);
    }

    #[tokio::test]
    async fn a_synchronisation_stamps_its_connection_and_only_it() {
        let db = Db::open_in_memory().unwrap();
        let rows = db
            .call(|conn| {
                conn.execute(
                    "INSERT INTO connections(id, broker, label, environment)
                     VALUES('autre', 'TRADE_REPUBLIC', 'Autre', 'DEMO')",
                    [],
                )?;
                mark_synced(conn, "tr", 1_800_000_000)?;
                assert!(mark_synced(conn, "inconnue", 1).is_err());
                list(conn)
            })
            .await
            .unwrap();
        let stamp = |id: &str| {
            let row = rows.iter().find(|row| row.id == id).unwrap();
            (row.last_sync_at, row.data_as_of)
        };
        assert_eq!(stamp("tr"), (Some(1_800_000_000), Some(1_800_000_000)));
        assert_eq!(stamp("autre"), (None, None));
    }

    #[tokio::test]
    async fn a_connection_is_created_once_and_tells_when_its_environment_changes() {
        let db = Db::open_in_memory().unwrap();
        let rows = db
            .call(|conn| {
                assert!(!ensure(conn, "ig", "IG", "IG", "DEMO", 100)?);
                assert!(!ensure(conn, "ig", "IG", "IG", "DEMO", 200)?);
                mark_synced(conn, "ig", 300)?;
                assert!(ensure(conn, "ig", "IG", "IG", "LIVE", 400)?);
                list(conn)
            })
            .await
            .unwrap();
        let ig = rows.iter().find(|row| row.id == "ig").unwrap();
        assert_eq!(ig.environment, "LIVE");
        // Created once, at the first connection; what was read is no longer true of the new one.
        assert_eq!(ig.created_at, Some(100));
        assert_eq!((ig.last_sync_at, ig.data_as_of), (None, None));
        assert_eq!(rows.len(), 2);
    }
}
