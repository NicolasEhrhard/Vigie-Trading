//! Printing of the reports (§ 5.2 of PLAN-3). Under Windows the screen calls `window.print()`
//! itself; this command serves the Mac, where only the window can open the print dialog.

use tauri::{AppHandle, Manager};

use crate::error::AppError;

/// Opens the print dialog of the main window.
#[tauri::command]
pub fn print_page(app: AppHandle) -> Result<(), AppError> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::Invalid("Fenêtre principale introuvable.".into()))?;
    window
        .print()
        .map_err(|error| AppError::Invalid(format!("Impression impossible : {error}")))
}
