//! Starts the GCS core and keeps it in step with the user's settings.

use std::path::PathBuf;

use gcs_core::{CoreConfig, DriverConfig, GcsHandle};
use gcs_types::Settings;
use tauri::{AppHandle, Runtime};

use crate::identity;

/// Default `.tlog` folder, inside the app's folder in Documents.
const TLOG_SUBDIR: &str = "tlogs";

/// The running core, managed as Tauri state.
#[derive(Debug, Clone)]
pub struct Gcs(pub GcsHandle);

/// Where `.tlog`s go for these settings, or `None` when recording is off.
pub fn tlog_dir<R: Runtime>(app: &AppHandle<R>, settings: &Settings) -> Option<PathBuf> {
    if !settings.tlog_enabled {
        return None;
    }
    if let Some(dir) = settings.tlog_dir.as_deref().filter(|d| !d.trim().is_empty()) {
        return Some(PathBuf::from(dir));
    }
    match identity::documents_dir(app) {
        Ok(base) => Some(base.join(TLOG_SUBDIR)),
        Err(err) => {
            tracing::warn!(%err, "no folder for telemetry logs; recording disabled");
            None
        }
    }
}

/// Starts the core on Tauri's tokio runtime.
pub fn start<R: Runtime>(app: &AppHandle<R>, settings: &Settings) -> Gcs {
    let config = DriverConfig {
        core: CoreConfig {
            gcs_system_id: settings.gcs_system_id,
            ..CoreConfig::default()
        },
        tlog_dir: tlog_dir(app, settings),
    };
    let _runtime = tauri::async_runtime::handle().inner().enter();
    Gcs(GcsHandle::spawn(config))
}

/// Applies changed settings to the running core.
pub fn apply<R: Runtime>(
    app: &AppHandle<R>,
    gcs: &Gcs,
    settings: &Settings,
) -> Result<(), gcs_core::DriverError> {
    gcs.0.set_gcs_system_id(settings.gcs_system_id)?;
    gcs.0.set_tlog_dir(tlog_dir(app, settings))
}
