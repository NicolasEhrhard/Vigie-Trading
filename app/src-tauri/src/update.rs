//! Updates of the application (§ 5.3 of PLAN-3), through `tauri-plugin-updater`, called from Rust only.
//! Nothing is installed without a click of the user: `update_install` installs only what
//! `update_check` found, and the plugin refuses a file whose signature does not match the public key.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::error::AppError;

pub const UPDATE_PROGRESS: &str = "update-progress";
/// At most 4 progress events a second.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

const NOTHING_TO_INSTALL: &str = "Aucune mise à jour à installer.";
const BAD_SIGNATURE: &str = "La mise à jour n'est pas signée correctement : rien n'a été installé.";

/// The update found by the last check, kept for the install.
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    /// `YYYY-MM-DD`, when the release gives one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u64>,
}

/// A message the user can read; the details go to the log.
fn readable(error: UpdaterError) -> AppError {
    tracing::warn!("update: {error}");
    let text = match error {
        UpdaterError::Minisign(_) | UpdaterError::Base64(_) | UpdaterError::SignatureUtf8(_) => {
            BAD_SIGNATURE.to_owned()
        }
        UpdaterError::ReleaseNotFound => "Aucune version publiée n'a été trouvée.".to_owned(),
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) | UpdaterError::Http(_) => {
            "Impossible de joindre le serveur des mises à jour. Vérifie la connexion Internet."
                .to_owned()
        }
        other => format!("Mise à jour impossible : {other}"),
    };
    AppError::Invalid(text)
}

/// Takes the update kept by the last check.
async fn take(pending: &PendingUpdate) -> Result<Update, AppError> {
    pending
        .0
        .lock()
        .await
        .take()
        .ok_or_else(|| AppError::Invalid(NOTHING_TO_INSTALL.into()))
}

/// Asks the release server whether a newer version exists.
#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateInfo>, AppError> {
    let found = match app.updater().map_err(readable)?.check().await {
        Ok(found) => found,
        // No version published for this system (the Mac, for now).
        Err(UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_)) => None,
        Err(error) => return Err(readable(error)),
    };
    let info = found.as_ref().map(|update| UpdateInfo {
        version: update.version.clone(),
        notes: update.body.clone().unwrap_or_default(),
        date: update.date.map(|date| date.date().to_string()),
    });
    *pending.0.lock().await = found;
    Ok(info)
}

/// Downloads and installs the update found by `update_check`, then restarts the application.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<(), AppError> {
    let update = take(&pending).await?;
    let mut received: u64 = 0;
    let mut last = Instant::now() - PROGRESS_EVERY;
    let emitter = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                if last.elapsed() >= PROGRESS_EVERY {
                    last = Instant::now();
                    let _ = emitter.emit(UPDATE_PROGRESS, Progress { received, total });
                }
            },
            || {},
        )
        .await
        .map_err(readable)?;
    // Under Windows the installer has already closed the application; elsewhere it starts again here.
    app.restart();
}

/// The version of the running application.
#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn install_without_check_refuses() {
        let pending = PendingUpdate::default();
        let error = take(&pending).await.err().expect("nothing to install");
        assert_eq!(error.to_string(), NOTHING_TO_INSTALL);
    }

    #[test]
    fn version_of_the_package_matches_the_configuration() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
    }
}
