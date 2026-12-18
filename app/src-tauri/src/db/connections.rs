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
}
