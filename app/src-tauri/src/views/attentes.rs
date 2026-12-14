//! « Attentes et résultats » (PLAN-5 § 5.1): the dossier of a period, the import of a file
//! and what the user alone decides about what is kept.

use chrono::Utc;
use serde::Serialize;
use tauri::State;

use crate::db::{expectations as store, repo};
use crate::domain::expectations::{self, Line};
use crate::error::AppError;
use crate::state::AppState;

/// A file of a few thousand lines is far more than a portfolio needs.
const IMPORT_LIMIT: usize = 1_000_000;

#[derive(Debug, Serialize)]
pub struct ArchiveState {
    enabled: bool,
    /// Observations taken from the cache when turning it on.
    added: u32,
    /// Answers whose symbol belongs to several instruments.
    excluded: u32,
}

#[tauri::command]
pub async fn expectations_archive(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ArchiveState, AppError> {
    state
        .db
        .call(move |conn| {
            repo::setting_set(
                conn,
                store::ARCHIVE_SETTING,
                if enabled { "1" } else { "0" },
            )?;
            let (added, excluded) = if enabled {
                store::archive_cache(conn)?
            } else {
                (0, 0)
            };
            Ok(ArchiveState {
                enabled,
                added,
                excluded,
            })
        })
        .await
}

#[tauri::command]
pub async fn expectations_archive_state(state: State<'_, AppState>) -> Result<bool, AppError> {
    state.db.call(|conn| store::archive_enabled(conn)).await
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RowState {
    New,
    Duplicate,
    Error,
}

#[derive(Debug, Serialize)]
pub struct ImportRow {
    line: usize,
    state: RowState,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    message: String,
}

#[derive(Debug, Serialize)]
pub struct ImportReport {
    rows: Vec<ImportRow>,
    added: usize,
    duplicates: usize,
    errors: usize,
    /// Whether anything was written.
    committed: bool,
}

/// Writes the lines in one transaction, kept only when `commit` is asked and no line is
/// wrong: the preview runs the very same code.
fn import(
    conn: &mut rusqlite::Connection,
    text: &str,
    commit: bool,
    now: i64,
) -> Result<ImportReport, AppError> {
    if text.len() > IMPORT_LIMIT {
        return Err(AppError::Invalid(
            "Fichier trop grand (1 Mo au plus).".into(),
        ));
    }
    let lines = expectations::read_import(text, now).map_err(AppError::Invalid)?;
    let tx = conn.transaction()?;
    let mut rows = Vec::new();
    for (number, line) in lines {
        let row = match line {
            Err(message) => ImportRow {
                line: number,
                state: RowState::Error,
                isin: None,
                message,
            },
            Ok(line) => {
                let (isin, added, what) = match &line {
                    Line::Estimate(isin, estimate) => (
                        isin,
                        store::estimate_record(&tx, isin, estimate)?,
                        format!("attendu, période au {}", estimate.period_end),
                    ),
                    Line::Reported(isin, reported) => (
                        isin,
                        store::reported_record(&tx, isin, reported)?,
                        format!("publié, période au {}", reported.period_end),
                    ),
                };
                ImportRow {
                    line: number,
                    state: if added {
                        RowState::New
                    } else {
                        RowState::Duplicate
                    },
                    isin: Some(isin.clone()),
                    message: what,
                }
            }
        };
        rows.push(row);
    }
    let count = |state: RowState| rows.iter().filter(|row| row.state == state).count();
    let (added, duplicates, errors) = (
        count(RowState::New),
        count(RowState::Duplicate),
        count(RowState::Error),
    );
    let committed = commit && errors == 0 && added > 0;
    if committed {
        tx.commit()?;
    }
    Ok(ImportReport {
        rows,
        added,
        duplicates,
        errors,
        committed,
    })
}

#[tauri::command]
pub async fn expectations_import(
    state: State<'_, AppState>,
    text: String,
    commit: bool,
) -> Result<ImportReport, AppError> {
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| import(conn, &text, commit, now))
        .await
}

/// Erases what is kept of the results of one instrument; the screen confirms first.
#[tauri::command]
pub async fn expectations_delete(
    state: State<'_, AppState>,
    isin: String,
) -> Result<usize, AppError> {
    state
        .db
        .call(move |conn| store::delete_dossier(conn, &isin))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const FILE: &str = include_str!("../../../docs/exemples/attentes.csv");

    #[tokio::test]
    async fn previews_without_writing_then_imports_once() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let now = 1_797_000_000;
            let preview = import(conn, FILE, false, now)?;
            assert_eq!((preview.added, preview.committed), (2, false));
            assert!(store::estimates(conn, "US0000000002")?.is_empty());
            assert!(import(conn, FILE, true, now)?.committed);
            let again = import(conn, FILE, true, now + 60)?;
            assert_eq!((again.added, again.duplicates), (0, 2));
            assert_eq!(store::estimates(conn, "US0000000002")?.len(), 1);
            // One wrong line and nothing at all is written.
            let wrong = format!(
                "{}\nUS0000000002;DEMO;2026-12-31;;2026-12-01;estimate;USD;adjusted;1.4;;demo\nx;y",
                expectations::IMPORT_HEADER
            );
            let refused = import(conn, &wrong, true, now)?;
            assert_eq!((refused.errors, refused.committed), (1, false));
            assert_eq!(store::estimates(conn, "US0000000002")?.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
