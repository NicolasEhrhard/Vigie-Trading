//! The connections, read only (PLAN-7 § 2). The screen does not call it yet: it serves the
//! tests and the screen of the connections of the next step.

use serde::Serialize;
use tauri::State;

use crate::broker::{catalogue, Capabilities, Connector};
use crate::db::{connections, Db};
use crate::error::AppError;
use crate::state::AppState;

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
}

#[tauri::command]
pub async fn connections_list(state: State<'_, AppState>) -> Result<Vec<ConnectionView>, AppError> {
    connections_at(&state.db).await
}

/// A connection whose broker the catalogue does not know is left out: it was written by a
/// later version, and nothing could read it.
pub(crate) async fn connections_at(db: &Db) -> Result<Vec<ConnectionView>, AppError> {
    let rows = db.call(|conn| connections::list(conn)).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let entry = catalogue::find(&row.broker)?;
            let connector = Connector::of_broker(&row.broker)?;
            Some(ConnectionView {
                colour: row.colour.unwrap_or_else(|| entry.colour.to_owned()),
                capabilities: connector.capabilities(),
                id: row.id,
                broker: row.broker,
                broker_name: entry.name.to_owned(),
                country: entry.country.to_owned(),
                label: row.label,
                environment: row.environment,
                last_sync_at: row.last_sync_at,
                data_as_of: row.data_as_of,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_the_connection_of_trade_republic_with_what_it_can_do() {
        let db = Db::open_in_memory().unwrap();
        let views = connections_at(&db).await.unwrap();
        assert_eq!(views.len(), 1);
        let view = &views[0];
        assert_eq!(view.id, "tr");
        assert_eq!(view.broker, "TRADE_REPUBLIC");
        assert_eq!(view.broker_name, "Trade Republic");
        assert_eq!(view.environment, "LIVE");
        assert_eq!(view.colour, "#2b2b2b");
        assert_eq!(view.capabilities, catalogue::TRADE_REPUBLIC_CAPABILITIES);
        assert_eq!(view.capabilities.families, [crate::broker::Family::Cash]);
        let json = serde_json::to_value(view).unwrap();
        assert_eq!(json["capabilities"]["access"], "UNOFFICIAL");
        assert_eq!(json["capabilities"]["livePrices"], true);
        assert_eq!(json["brokerName"], "Trade Republic");
    }

    #[tokio::test]
    async fn leaves_out_a_connection_of_a_broker_it_does_not_know() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment)
                 VALUES('x', 'COURTIER_FUTUR', 'Futur', 'LIVE')",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let views = connections_at(&db).await.unwrap();
        assert_eq!(
            views.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            ["tr"]
        );
    }
}
