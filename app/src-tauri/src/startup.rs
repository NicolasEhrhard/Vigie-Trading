//! What is said when Vigie cannot start: without it, the window closes at once and says nothing.

use std::error::Error;
use std::path::Path;

use crate::error::AppError;

const TITLE: &str = "Vigie ne peut pas démarrer";
const DOWNLOAD_PAGE: &str = "https://github.com/NicolasEhrhard/Vigie-Trading/releases/latest";

/// Writes the failure in the log, then shows it and waits for the box to be closed. To be called
/// from the main thread.
pub fn report(error: &(dyn Error + 'static), logs: Option<&Path>) {
    tracing::error!(%error, "application could not start");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(TITLE)
        .set_description(message(error, logs))
        .show();
}

fn message(error: &(dyn Error + 'static), logs: Option<&Path>) -> String {
    if let Some(newer @ AppError::NewerDatabase(_)) = error.downcast_ref::<AppError>() {
        return format!(
            "{newer}\n\nInstalle la dernière version de Vigie, tes données sont conservées :\n\
             {DOWNLOAD_PAGE}"
        );
    }
    let mut text = format!("Une erreur empêche Vigie de s'ouvrir :\n{error}");
    if let Some(logs) = logs {
        text.push_str(&format!("\n\nJournal : {}", logs.display()));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_database_says_what_to_install() {
        let text = message(&AppError::NewerDatabase(13), Some(Path::new("journaux")));

        assert!(
            text.contains("version plus récente de Vigie (version 13)"),
            "{text}"
        );
        assert!(text.contains(DOWNLOAD_PAGE), "{text}");
    }

    #[test]
    fn any_other_failure_names_the_cause_and_the_log() {
        let error = AppError::Secret("coffre fermé".to_owned());

        let text = message(&error, Some(Path::new("journaux")));

        assert!(text.contains("coffre fermé"), "{text}");
        assert!(text.contains("Journal : journaux"), "{text}");
    }
}
