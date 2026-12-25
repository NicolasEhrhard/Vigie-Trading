//! The import of a file of XTB (PLAN-11 lot 110) and of Linxea (PLAN-14 lot 142). The file comes with each question: nothing of
//! it is kept between two, nor its name.

use chrono::{NaiveDate, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::broker::model::Nature;
use crate::broker::{AccessKind, Connector};
use crate::commands::today;
use crate::db::connections;
use crate::error::AppError;
use crate::linxea::import::{self as linxea, ContractPreview};
use crate::state::AppState;
use crate::xtb::import::{self, Preview};
use crate::xtb::matching::{self, Choice, Match, Title, Verdict};
use crate::xtb::Online;

/// A title of the preview Vigie does not know, to search.
#[derive(Debug, Deserialize)]
pub struct Wanted {
    code: String,
    name: String,
}

#[derive(Debug, Serialize)]
pub struct Titles {
    /// In the order of the question.
    found: Vec<Match>,
    /// Some answers are missing: Trade Republic is not connected, or a service did not answer.
    partial: bool,
}

#[derive(Debug, Serialize)]
pub struct Checked {
    isin: String,
    #[serde(flatten)]
    verdict: Verdict,
}

/// What the file would add; writes nothing and asks nobody.
#[tauri::command]
pub async fn import_preview(
    state: State<'_, AppState>,
    content: String,
) -> Result<Preview, AppError> {
    let bytes = import::decode(&content)?;
    state
        .db
        .call(move |conn| import::preview(conn, &bytes))
        .await
}

/// Searches the ISIN of the titles Vigie does not know.
#[tauri::command]
pub async fn import_titles(
    state: State<'_, AppState>,
    titles: Vec<Wanted>,
) -> Result<Titles, AppError> {
    let titles: Vec<Title> = titles
        .into_iter()
        .map(|wanted| Title {
            code: wanted.code,
            name: wanted.name,
            nature: Nature::Other,
            held: false,
        })
        .collect();
    let channel = state.channel().ok();
    let online = Online {
        channel: channel.as_ref(),
        market: &state.market,
    };
    let matches = matching::propose(&state.db, &online, &titles).await?;
    Ok(Titles {
        found: matches.found,
        partial: matches.partial,
    })
}

/// Checks the ISIN typed or picked for a symbol.
#[tauri::command]
pub async fn import_check(
    state: State<'_, AppState>,
    code: String,
    isin: String,
) -> Result<Checked, AppError> {
    let online = Online {
        channel: None,
        market: &state.market,
    };
    let (isin, verdict) = matching::check(&online, &code, &isin).await?;
    Ok(Checked { isin, verdict })
}

/// Adds the operations; returns how many. `kind` says what an account never seen is.
#[tauri::command]
pub async fn import_commit(
    state: State<'_, AppState>,
    content: String,
    kind: Option<String>,
    choices: Vec<Choice>,
) -> Result<usize, AppError> {
    let bytes = import::decode(&content)?;
    let now = Utc::now().timestamp();
    let added = state
        .db
        .call(move |conn| import::commit(conn, &bytes, kind.as_deref(), &choices, now))
        .await?;
    state.accounts_changed();
    Ok(added)
}

/// Erases what the files of a connection gave, and nothing else (D10).
#[tauri::command]
pub async fn import_remove(state: State<'_, AppState>, connection: String) -> Result<(), AppError> {
    state.db.call(move |conn| remove(conn, &connection)).await?;
    state.accounts_changed();
    Ok(())
}

/// Only a connection read from files is erased: what the others read could not all come back.
fn remove(conn: &mut Connection, connection: &str) -> Result<(), AppError> {
    let from_file = connections::list(conn)?
        .iter()
        .filter(|row| row.id == connection)
        .filter_map(|row| Connector::of_broker(&row.broker))
        .any(|connector| connector.capabilities().access == AccessKind::FileImport);
    if !from_file {
        return Err(AppError::Invalid(format!(
            "Rien à retirer pour la connexion {connection}."
        )));
    }
    crate::db::imports::remove(conn, connection)
}

/// What a file of Linxea says of each contract; writes nothing.
#[tauri::command]
pub async fn insurance_preview(
    state: State<'_, AppState>,
    content: String,
) -> Result<Vec<ContractPreview>, AppError> {
    let bytes = import::decode(&content)?;
    state
        .db
        .call(move |conn| linxea::preview(conn, &bytes, today()))
        .await
}

/// Adds the statements of the file. `openings`: the day each contract was opened, if given.
#[tauri::command]
pub async fn insurance_commit(
    state: State<'_, AppState>,
    content: String,
    replace: bool,
    openings: Vec<Option<NaiveDate>>,
) -> Result<(), AppError> {
    let bytes = import::decode(&content)?;
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| linxea::commit(conn, &bytes, replace, &openings, now, today()))
        .await?;
    state.accounts_changed();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn only_a_connection_read_from_files_is_removed() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            connections::ensure(conn, "xtb", "XTB", "XTB", "LIVE", 1)?;
            connections::ensure(conn, "ig", "IG", "IG", "LIVE", 1)?;
            assert!(remove(conn, "tr").is_err());
            assert!(remove(conn, "ig").is_err());
            assert!(remove(conn, "inconnue").is_err());
            remove(conn, "xtb")?;
            let left: Vec<String> = connections::list(conn)?
                .into_iter()
                .map(|row| row.id)
                .collect();
            assert_eq!(left, ["ig", "tr"]);
            Ok(())
        })
        .await
        .unwrap();
    }
}
