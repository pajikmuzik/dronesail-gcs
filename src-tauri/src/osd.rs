//! Commands for ArduPilot's OSD parameter menus (ADR 0014).

use gcs_types::{OsdMenuLine, OsdMenuOp, OsdMenuResult};
use tauri::State;

use crate::error::AppError;
use crate::gcs::Gcs;

/// Reads the nine lines of menu screen 5 or 6.
#[tauri::command]
pub async fn osd_menu_read(
    gcs: State<'_, Gcs>,
    system_id: u8,
    screen: u8,
) -> Result<OsdMenuResult, AppError> {
    Ok(gcs.0.osd_menu(system_id, screen, OsdMenuOp::Read).await?)
}

/// Puts a parameter on a menu line and waits until the vehicle reads it back
/// as sent. The UI has shown the pilot the change before calling this; `held`
/// says that it also required a hold, without which nothing is written to an
/// armed vehicle.
#[tauri::command]
pub async fn osd_menu_set(
    gcs: State<'_, Gcs>,
    system_id: u8,
    screen: u8,
    line: u8,
    to: OsdMenuLine,
    held: bool,
) -> Result<OsdMenuResult, AppError> {
    tracing::info!(system_id, screen, line, param = %to.param, held, "OSD menu line requested");
    Ok(gcs
        .0
        .osd_menu(system_id, screen, OsdMenuOp::Set { line, to, held })
        .await?)
}
