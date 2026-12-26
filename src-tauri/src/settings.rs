//! Persistent user settings stored as JSON in the app config directory.
//!
//! Writes are atomic (write to a temporary file, then rename), so a crash
//! never leaves a half-written file. A file that cannot be parsed is moved
//! aside to `settings.json.corrupt` and defaults are used, so a bad file never
//! stops the app from starting.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use gcs_types::Settings;

use crate::error::AppError;

const FILE_NAME: &str = "settings.json";

#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl SettingsStore {
    /// Loads settings from `dir/settings.json`, creating `dir` if needed.
    pub fn load(dir: &Path) -> Result<Self, AppError> {
        fs::create_dir_all(dir)?;
        let path = dir.join(FILE_NAME);
        let current = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(settings) => settings,
                Err(err) => {
                    tracing::warn!(%err, path = %path.display(), "settings file is invalid; using defaults");
                    let backup = path.with_extension("json.corrupt");
                    if let Err(err) = fs::rename(&path, &backup) {
                        tracing::warn!(%err, "could not move the invalid settings file aside");
                    }
                    Settings::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(err) => return Err(err.into()),
        };
        Ok(Self {
            path,
            current: Mutex::new(current),
        })
    }

    /// Returns a copy of the current settings.
    pub fn get(&self) -> Settings {
        self.lock().clone()
    }

    /// Validates, stores and persists new settings; returns what was saved.
    pub fn set(&self, mut settings: Settings) -> Result<Settings, AppError> {
        if settings.gcs_system_id == 0 {
            return Err(AppError::InvalidData(
                "GCS system id must be between 1 and 255".into(),
            ));
        }
        settings.schema_version = gcs_types::settings::SETTINGS_SCHEMA_VERSION;
        write_atomic(&self.path, &serde_json::to_vec_pretty(&settings)?)?;
        *self.lock() = settings.clone();
        // Without the values: a map address can hold the user's key, and logs go
        // into bug reports.
        tracing::info!("settings saved");
        Ok(settings)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Settings> {
        // A poisoned lock only means another thread panicked mid-update; the
        // stored value is still a complete `Settings`, so keep using it.
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gcs_types::{ThemePreference, UnitSystem};

    #[test]
    fn round_trip_persists_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path()).unwrap();
        assert_eq!(store.get(), Settings::default());

        let wanted = Settings {
            theme: ThemePreference::Dark,
            units: UnitSystem::Imperial,
            ..Settings::default()
        };
        store.set(wanted.clone()).unwrap();

        let reloaded = SettingsStore::load(dir.path()).unwrap();
        assert_eq!(reloaded.get(), wanted);
    }

    #[test]
    fn invalid_file_is_moved_aside_and_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE_NAME), "{ not json").unwrap();

        let store = SettingsStore::load(dir.path()).unwrap();

        assert_eq!(store.get(), Settings::default());
        assert!(dir.path().join("settings.json.corrupt").exists());
    }

    #[test]
    fn system_id_zero_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path()).unwrap();
        let bad = Settings {
            gcs_system_id: 0,
            ..Settings::default()
        };
        assert!(store.set(bad).is_err());
        assert_eq!(store.get().gcs_system_id, 255);
    }
}
