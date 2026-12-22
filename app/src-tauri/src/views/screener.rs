//! The Screener: every company read, with its marks. The order is made on the screen, where the
//! choices of the user change it at once.

use std::collections::HashMap;

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::db::repo::{self, Whose};
use crate::domain::screener::{companies, place_of, Company, Line, PLACES};
use crate::error::AppError;
use crate::market::screener::{MAX_AGE, SCREENER};
use crate::market::YAHOO;
use crate::state::AppState;

#[derive(Serialize)]
pub struct Row {
    #[serde(flatten)]
    company: Company,
    /// Set when the user holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
}

#[derive(Serialize)]
pub struct Due {
    code: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screener {
    companies: Vec<Row>,
    /// When the oldest exchange shown was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    as_of: Option<i64>,
    /// The exchanges to read again, or for the first time.
    due: Vec<Due>,
}

/// The ISIN held behind each Yahoo symbol.
fn held_symbols(conn: &Connection, whose: &Whose) -> Result<HashMap<String, String>, AppError> {
    let mut found = HashMap::new();
    for row in repo::held(conn, whose)? {
        for source in repo::sources(conn, &row.isin)? {
            if source.source == YAHOO {
                found.insert(source.symbol, row.isin.clone());
            }
        }
    }
    Ok(found)
}

pub(crate) fn build(conn: &Connection, whose: &Whose, now: i64) -> Result<Screener, AppError> {
    let mut lines = Vec::new();
    let mut as_of: Option<i64> = None;
    let mut due = Vec::new();
    for place in &PLACES {
        let kept: Option<(String, i64)> = conn
            .query_row(
                "SELECT json, fetched_at FROM market_documents
                 WHERE source = ?1 AND symbol = ?2 AND topic = ?3",
                [YAHOO, place.code, SCREENER],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        // What an older version kept in another form is read again.
        let kept = kept.and_then(|(json, at)| {
            let list: Vec<Line> = serde_json::from_str(&json).ok()?;
            Some((list, at))
        });
        if kept.as_ref().is_none_or(|(_, at)| now - at >= MAX_AGE) {
            due.push(Due {
                code: place.code,
                label: place.label,
            });
        }
        if let Some((list, at)) = kept {
            as_of = Some(as_of.map_or(at, |oldest| oldest.min(at)));
            lines.extend(list.into_iter().map(|line| (place, line)));
        }
    }
    let held = held_symbols(conn, whose)?;
    let companies = companies(lines)
        .into_iter()
        .map(|company| Row {
            isin: company
                .symbols
                .iter()
                .find_map(|symbol| held.get(symbol).cloned()),
            company,
        })
        .collect();
    Ok(Screener {
        companies,
        as_of,
        due,
    })
}

/// What is kept, without asking anyone.
#[tauri::command]
pub async fn screener_get(
    state: State<'_, AppState>,
    connection: String,
) -> Result<Screener, AppError> {
    let whose = Whose::Of(connection);
    let now = Utc::now().timestamp();
    state.db.call(move |conn| build(conn, &whose, now)).await
}

/// Reads one exchange again.
#[tauri::command]
pub async fn screener_update(state: State<'_, AppState>, code: String) -> Result<(), AppError> {
    let place =
        place_of(&code).ok_or_else(|| AppError::Invalid(format!("Place inconnue : {code}")))?;
    state.market.update_screener(place).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn tells_which_exchanges_are_due() {
        let db = Db::open_in_memory().unwrap();
        let view = db
            .call(|conn| {
                repo::market_document_save(conn, YAHOO, "PAR", SCREENER, "[]", 1_000)?;
                repo::market_document_save(conn, YAHOO, "NYQ", SCREENER, "{}", 1_000)?;
                build(conn, &Whose::Every, 1_000 + MAX_AGE - 1)
            })
            .await
            .unwrap();
        assert_eq!(view.as_of, Some(1_000));
        assert!(view.due.iter().all(|due| due.code != "PAR"));
        // Unreadable: asked again.
        assert!(view.due.iter().any(|due| due.code == "NYQ"));
        assert_eq!(view.due.len(), PLACES.len() - 1);
    }
}
