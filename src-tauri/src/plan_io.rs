//! Importing and exporting mission files through native dialogs. The dialog,
//! the reading and the writing all happen here, so the web view never names
//! a path: it can only reach the file the pilot picked.

use std::path::{Path, PathBuf};

use gcs_core::plan_files;
use gcs_types::{MissionType, PlanFile, PlanFileError, PlanFileFormat, PlanImport};
use serde::Deserialize;
use specta::Type;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::error::AppError;

/// Mission files are small; anything bigger is not one.
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Extensions offered in the open dialog.
const OPEN_EXTENSIONS: &[&str] = &["waypoints", "txt", "plan", "mission", "fence", "rally"];

/// What to export, and the dialog's texts (translated by the UI).
#[derive(Debug, Clone, Deserialize, Type)]
pub struct PlanExportRequest {
    pub plan: PlanFile,
    pub format: PlanFileFormat,
    /// For `.waypoints`, which list to write (the format holds one).
    pub mission_type: MissionType,
    pub title: String,
    /// Suggested file name without an extension.
    pub file_stem: String,
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

pub(crate) fn into_path(picked: FilePath) -> Result<PathBuf, AppError> {
    picked
        .into_path()
        .map_err(|e| AppError::Io(format!("unusable file path: {e}")))
}

/// Shows an open dialog and reads the mission file the pilot picks.
#[tauri::command]
pub async fn plan_import(app: AppHandle, title: String, filter_name: String) -> Result<PlanImport, AppError> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(filter_name, OPEN_EXTENSIONS);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    let Some(picked) = picked else {
        return Ok(PlanImport::Cancelled);
    };
    let path = into_path(picked)?;
    let name = file_name(&path);
    let size = tokio::fs::metadata(&path).await?.len();
    if size > MAX_FILE_BYTES {
        tracing::warn!(file = %name, size, "mission file too large");
        return Ok(PlanImport::Failed {
            file_name: name,
            error: PlanFileError::UnknownFormat,
        });
    }
    let bytes = tokio::fs::read(&path).await?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(match plan_files::parse(&text) {
        Ok(plan) => {
            tracing::info!(file = %name, "mission file imported");
            PlanImport::Loaded {
                file_name: name,
                plan,
            }
        }
        Err(error) => {
            tracing::warn!(file = %name, ?error, "mission file not readable");
            PlanImport::Failed {
                file_name: name,
                error,
            }
        }
    })
}

/// Shows a save dialog and writes the plan. Returns the file name, or
/// `None` if the pilot closed the dialog.
#[tauri::command]
pub async fn plan_export(app: AppHandle, request: PlanExportRequest) -> Result<Option<String>, AppError> {
    let (extension, text) = match request.format {
        PlanFileFormat::QgcPlan => ("plan", plan_files::write_plan(&request.plan)),
        PlanFileFormat::Waypoints => {
            let list = match request.mission_type {
                MissionType::Mission => &request.plan.mission,
                MissionType::Fence => &request.plan.fence,
                MissionType::Rally => &request.plan.rally,
            };
            (
                "waypoints",
                plan_files::write_waypoints(list.as_deref().unwrap_or_default()),
            )
        }
    };
    let dialog = app
        .dialog()
        .file()
        .set_title(request.title)
        .set_file_name(format!("{}.{extension}", request.file_stem))
        .add_filter(extension, &[extension]);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = into_path(picked)?;
    tokio::fs::write(&path, text).await?;
    let name = file_name(&path);
    tracing::info!(file = %name, "mission file exported");
    Ok(Some(name))
}
