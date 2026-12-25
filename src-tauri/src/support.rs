//! Help with a problem: the page for bug reports and the folder of the log
//! files (ADR 0031). Both addresses are fixed here, so the web view can't make
//! the system open anything else.

use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::error::AppError;

/// Lists the forms for a new issue. Nothing is added to the address: what goes
/// into a report is up to the user.
const REPORT_URL: &str = "https://github.com/pajikmuzik/dronesail-gcs/issues/new/choose";

/// Opens the page for bug reports in the user's browser.
#[tauri::command]
pub async fn open_report_page(app: AppHandle) -> Result<(), AppError> {
    app.opener()
        .open_url(REPORT_URL, None::<&str>)
        .map_err(|err| AppError::Io(err.to_string()))
}

/// Opens the folder with the app's log files in the file manager.
#[tauri::command]
pub async fn open_log_folder(app: AppHandle) -> Result<(), AppError> {
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|err| AppError::Io(err.to_string()))?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|err| AppError::Io(err.to_string()))
}
