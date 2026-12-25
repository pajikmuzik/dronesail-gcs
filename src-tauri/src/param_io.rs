//! Parameter files and writes: saving and opening `.param` files through
//! native dialogs (as with mission files, the web view never names a path),
//! and writing one parameter (ADR 0007).

use gcs_core::params::{self, ParamOp};
use gcs_types::{ParamError, ParamFile, ParamImport, ParamResult, ParamSetResult};
use serde::Deserialize;
use specta::Type;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::AppError;
use crate::gcs::Gcs;
use crate::plan_io::{MAX_FILE_BYTES, file_name, into_path};

/// What to export, and the dialog's title (translated by the UI).
#[derive(Debug, Clone, Deserialize, Type)]
pub struct ParamExportRequest {
    pub system_id: u8,
    pub title: String,
    /// Suggested file name without an extension.
    pub file_stem: String,
}

/// How an export ended.
#[derive(Debug, Clone, serde::Serialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ParamExport {
    Saved { file_name: String, count: u32 },
    Cancelled,
    Failed { error: ParamError },
}

/// Shows a save dialog and writes the vehicle's parameters, as last
/// downloaded and kept current, in Mission Planner's `NAME,VALUE` format.
#[tauri::command]
pub async fn params_export(
    app: AppHandle,
    gcs: State<'_, Gcs>,
    request: ParamExportRequest,
) -> Result<ParamExport, AppError> {
    let list = match gcs.0.params(request.system_id, ParamOp::Get).await? {
        ParamResult::Done { list } => list,
        ParamResult::Failed { error } => return Ok(ParamExport::Failed { error }),
    };
    let firmware = gcs
        .0
        .subscribe()
        .borrow()
        .vehicles
        .iter()
        .find(|v| v.system_id == request.system_id)
        .and_then(|v| v.firmware_version.clone());
    let mut comments = vec![format!(
        "Parameters of vehicle {}, saved by DroneSail GCS {}",
        request.system_id,
        env!("CARGO_PKG_VERSION")
    )];
    if let Some(version) = firmware {
        comments.push(format!("Firmware {version}"));
    }
    let text = params::write_param_file(&list.params, &comments);
    let dialog = app
        .dialog()
        .file()
        .set_title(request.title)
        .set_file_name(format!("{}.param", request.file_stem))
        .add_filter("param", &["param"]);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    let Some(picked) = picked else {
        return Ok(ParamExport::Cancelled);
    };
    let path = into_path(picked)?;
    tokio::fs::write(&path, text).await?;
    let name = file_name(&path);
    tracing::info!(file = %name, count = list.params.len(), "parameters exported");
    Ok(ParamExport::Saved {
        file_name: name,
        count: list.params.len() as u32,
    })
}

/// Writes one parameter and waits until the vehicle echoed the value. The
/// UI has shown the pilot the change before calling this; `held` says that it
/// also required a hold, without which nothing is written to an armed vehicle.
#[tauri::command]
pub async fn params_set(
    gcs: State<'_, Gcs>,
    system_id: u8,
    name: String,
    value: f64,
    held: bool,
) -> Result<ParamSetResult, AppError> {
    tracing::info!(system_id, %name, value, held, "parameter write requested");
    Ok(gcs.0.param_set(system_id, name, value, held).await?)
}

/// Shows an open dialog and reads the `.param` file the pilot picks, to
/// compare it with the vehicle. Nothing is written.
#[tauri::command]
pub async fn params_import(app: AppHandle, title: String) -> Result<ParamImport, AppError> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter("param", &["param", "parm", "txt"]);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    let Some(picked) = picked else {
        return Ok(ParamImport::Cancelled);
    };
    let path = into_path(picked)?;
    let name = file_name(&path);
    let size = tokio::fs::metadata(&path).await?.len();
    if size > MAX_FILE_BYTES {
        tracing::warn!(file = %name, size, "parameter file too large");
        return Ok(ParamImport::Failed {
            error: format!("{name}: larger than {} MB", MAX_FILE_BYTES / 1024 / 1024),
        });
    }
    let bytes = tokio::fs::read(&path).await?;
    let (entries, skipped_lines) = params::read_param_file(&String::from_utf8_lossy(&bytes));
    tracing::info!(file = %name, count = entries.len(), skipped = skipped_lines.len(), "parameter file opened");
    Ok(ParamImport::Loaded {
        file: ParamFile {
            file_name: name,
            entries,
            skipped_lines,
        },
    })
}
