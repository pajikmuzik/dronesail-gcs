//! Opens the window maximised again if it was left that way.
//!
//! Kept in a file of its own: the page writes the settings as a whole, and
//! would overwrite a value that changes behind its back.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime, WebviewWindow, Window};

use crate::error::AppError;
use crate::settings::write_atomic;

const FILE_NAME: &str = "window.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    maximized: bool,
}

#[derive(Debug)]
pub struct WindowState {
    path: PathBuf,
    saved: Mutex<Saved>,
}

impl WindowState {
    /// A missing or broken file counts as "not maximised".
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE_NAME);
        let saved = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            saved: Mutex::new(saved),
        }
    }

    pub fn restore<R: Runtime>(&self, window: &WebviewWindow<R>) {
        if self.lock().maximized
            && let Err(err) = window.maximize()
        {
            tracing::warn!(%err, "could not maximise the window");
        }
    }

    /// Writes the file only if the value changed.
    fn set(&self, maximized: bool) -> Result<(), AppError> {
        let mut saved = self.lock();
        let new = Saved { maximized };
        if *saved != new {
            write_atomic(&self.path, &serde_json::to_vec(&new)?)?;
            *saved = new;
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Saved> {
        self.saved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Call when the window changes size, and when it closes: on Linux the new
/// size can come before the news that the window is maximised.
pub fn remember<R: Runtime>(window: &Window<R>) {
    // Before setup finished.
    let Some(state) = window.try_state::<WindowState>() else {
        return;
    };
    // Windows says "not maximised" for a minimised window.
    if window.is_minimized().unwrap_or(true) || window.is_fullscreen().unwrap_or(true) {
        return;
    }
    if let Ok(maximized) = window.is_maximized()
        && let Err(err) = state.set(maximized)
    {
        tracing::warn!(%err, "could not save the window's state");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_state_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let state = WindowState::load(dir.path());
        assert!(!state.lock().maximized);
        state.set(false).unwrap();
        assert!(!dir.path().join(FILE_NAME).exists());

        state.set(true).unwrap();
        assert!(WindowState::load(dir.path()).lock().maximized);

        state.set(false).unwrap();
        assert!(!WindowState::load(dir.path()).lock().maximized);
    }

    #[test]
    fn a_broken_file_counts_as_not_maximised() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE_NAME), "{ not json").unwrap();
        assert!(!WindowState::load(dir.path()).lock().maximized);
    }
}
