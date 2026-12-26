//! The app's name, its folders, and what is left of its first name.
//!
//! The app was called "DRC GCS" (`cz.vut.drc.gcs`) until M7 (ADR 0018). The
//! operating system names the settings, cache and log folders after the app
//! ID, so a new ID starts with empty folders. [`adopt_old_settings`] brings the
//! settings along once. Recordings stay where they are.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

/// Sent with every download. Map servers ask for a name they can recognise.
pub const USER_AGENT: &str = concat!("DroneSail-GCS/", env!("CARGO_PKG_VERSION"));

/// The same with a contact address, which OpenStreetMap's tile usage policy
/// asks for.
pub const USER_AGENT_WITH_CONTACT: &str = concat!(
    "DroneSail-GCS/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/pajikmuzik/dronesail-gcs)"
);

const OLD_APP_ID: &str = "cz.vut.drc.gcs";
const SETTINGS_FILES: [&str; 2] = ["settings.json", "settings.json.corrupt"];

/// The app's folder in the user's Documents, and the one used before M7.
const DOCUMENTS_DIR: &str = "DroneSail GCS";
const OLD_DOCUMENTS_DIR: &str = "DRC GCS";

/// Where recordings and downloaded logs go: a folder in the user's Documents.
pub fn documents_dir<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<PathBuf> {
    let base = app.path().document_dir().or_else(|_| app.path().app_data_dir())?;
    Ok(documents_dir_in(&base))
}

/// Someone who already has recordings keeps one folder, under its old name.
fn documents_dir_in(base: &Path) -> PathBuf {
    let old = base.join(OLD_DOCUMENTS_DIR);
    if old.is_dir() {
        old
    } else {
        base.join(DOCUMENTS_DIR)
    }
}

/// Copies the settings saved under the old app ID, if this app has none yet.
/// The old folder is left as it is.
pub fn adopt_old_settings(config_dir: &Path) {
    // A broken file that was moved aside also means the app has run before.
    if SETTINGS_FILES.iter().any(|name| config_dir.join(name).exists()) {
        return;
    }
    let Some(old) = config_dir
        .parent()
        .map(|parent| parent.join(OLD_APP_ID).join(SETTINGS_FILES[0]))
        .filter(|file| file.is_file())
    else {
        return;
    };
    let copied = std::fs::read(&old)
        .and_then(|bytes| crate::whole_file::write(&config_dir.join(SETTINGS_FILES[0]), &bytes));
    match copied {
        Ok(()) => tracing::info!(from = %old.display(), "copied the settings of DRC GCS"),
        Err(err) => tracing::warn!(%err, "could not copy the settings of DRC GCS; using defaults"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A config folder for the new ID beside an old one with settings in it.
    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(OLD_APP_ID);
        fs::create_dir(&old).unwrap();
        fs::write(old.join("settings.json"), "old").unwrap();
        let new = base.path().join("io.github.pajikmuzik.dronesail");
        (base, old.join("settings.json"), new)
    }

    /// The update check compares the version of `tauri.conf.json`; the page and
    /// the log show the one of `Cargo.toml` (ADR 0035).
    #[test]
    fn every_file_names_the_same_version() {
        for file in [
            include_str!("../tauri.conf.json"),
            include_str!("../../package.json"),
        ] {
            let json: serde_json::Value = serde_json::from_str(file).unwrap();
            assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
        }
    }

    #[test]
    fn old_settings_are_copied_once() {
        let (_base, old, new) = folders();
        let settings = new.join("settings.json");

        adopt_old_settings(&new);
        assert_eq!(fs::read_to_string(&settings).unwrap(), "old");
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");

        fs::write(&settings, "changed").unwrap();
        adopt_old_settings(&new);
        assert_eq!(fs::read_to_string(&settings).unwrap(), "changed");
    }

    #[test]
    fn old_settings_do_not_replace_a_broken_file() {
        let (_base, _old, new) = folders();
        fs::create_dir(&new).unwrap();
        fs::write(new.join("settings.json.corrupt"), "{").unwrap();

        adopt_old_settings(&new);
        assert!(!new.join("settings.json").exists());
    }

    #[test]
    fn a_new_user_starts_without_settings() {
        let base = tempfile::tempdir().unwrap();
        let new = base.path().join("io.github.pajikmuzik.dronesail");
        adopt_old_settings(&new);
        assert!(!new.exists());
    }

    #[test]
    fn recordings_stay_in_the_folder_that_exists() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(documents_dir_in(base.path()), base.path().join("DroneSail GCS"));
        fs::create_dir(base.path().join("DRC GCS")).unwrap();
        assert_eq!(documents_dir_in(base.path()), base.path().join("DRC GCS"));
    }
}
