//! Error type returned by Tauri commands.
//!
//! It serializes as `{ "kind": "...", "message": "..." }` so the UI can show a
//! readable message and branch on the kind.

use serde::Serialize;
use specta::Type;

#[derive(Debug, thiserror::Error, Serialize, Type)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum AppError {
    /// Reading or writing a file failed.
    #[error("file error: {0}")]
    Io(String),
    /// Stored or submitted data could not be (de)serialized.
    #[error("invalid data: {0}")]
    InvalidData(String),
    /// The GCS core stopped (only while the app is shutting down).
    #[error("GCS core: {0}")]
    Core(String),
    /// A simulator could not be found or started.
    #[error("SITL: {0}")]
    Sitl(String),
    /// A board is being flashed; nothing else may use the USB ports.
    #[error("{0}")]
    Flashing(String),
}

impl From<gcs_core::DriverError> for AppError {
    fn from(err: gcs_core::DriverError) -> Self {
        Self::Core(err.to_string())
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::InvalidData(err.to_string())
    }
}
