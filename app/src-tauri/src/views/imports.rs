//! The import of a file of XTB (PLAN-11 lot 110). The file comes with each question: nothing of
//! it is kept between two, nor its name.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::broker::catalogue::XTB_CONNECTION;
use crate::broker::model::Nature;
use crate::error::AppError;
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

/// Erases what the files of XTB gave, and nothing else (D10).
#[tauri::command]
pub async fn import_remove(state: State<'_, AppState>) -> Result<(), AppError> {
    state
        .db
        .call(|conn| crate::db::imports::remove(conn, XTB_CONNECTION))
        .await?;
    state.accounts_changed();
    Ok(())
}
