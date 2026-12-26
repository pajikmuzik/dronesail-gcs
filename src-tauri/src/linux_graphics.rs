//! Keeps the page from freezing with NVIDIA's own driver on Linux (ADR 0034).
//!
//! For the frames WebKitGTK draws, that driver opens a `sync_file` and may
//! never close it. Once the page's process has all the files it may open,
//! usually 1024, the page stands still. So the app raises the limit as far as
//! it may, and says in good time that it should be started again.

/// The part of the limit in use from which the app should be started again.
#[cfg(any(target_os = "linux", test))]
const RESTART_AT_PERCENT: u64 = 80;

#[cfg(any(target_os = "linux", test))]
fn restart_due(open: u64, limit: u64) -> bool {
    open >= limit / 100 * RESTART_AT_PERCENT
}

/// Whether the app should be started again soon; `None` if this computer
/// doesn't have the fault.
#[tauri::command]
pub async fn restart_due_for_graphics() -> Option<bool> {
    #[cfg(target_os = "linux")]
    return linux::check();
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(target_os = "linux")]
pub use linux::{log_limit, raise_limit};

#[cfg(target_os = "linux")]
mod linux {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    use std::{fs, path::Path};

    /// Only NVIDIA's own driver has this file, nouveau doesn't.
    fn has_nvidia_driver() -> bool {
        Path::new("/proc/driver/nvidia/version").exists()
    }

    fn limit() -> u64 {
        getrlimit(Resource::Nofile).current.unwrap_or(u64::MAX)
    }

    /// To be called before anything else: the web view's processes get the
    /// limit that this one has when they start.
    pub fn raise_limit() {
        if !has_nvidia_driver() {
            return;
        }
        let maximum = getrlimit(Resource::Nofile).maximum;
        // If it fails, the lower limit stays, and `check` goes by that.
        let _ = setrlimit(
            Resource::Nofile,
            Rlimit {
                current: maximum,
                maximum,
            },
        );
    }

    /// For the log, which isn't open yet when the limit is raised.
    pub fn log_limit() {
        if has_nvidia_driver() {
            tracing::info!(open_files = limit(), "NVIDIA driver found, limit of open files");
        }
    }

    /// The most files that one page process of this app has open.
    fn page_files() -> Option<u64> {
        let parent = format!("PPid:\t{}", std::process::id());
        fs::read_dir("/proc")
            .ok()?
            .flatten()
            .map(|process| process.path())
            .filter(|process| {
                // The system cuts names to 15 characters.
                fs::read_to_string(process.join("status")).is_ok_and(|status| {
                    status.starts_with("Name:\tWebKitWebProces\n")
                        && status.lines().any(|line| line == parent)
                })
            })
            .filter_map(|process| {
                let files = process.join("fd");
                // Linux 6.2 and newer give the number as the folder's size.
                match fs::metadata(&files).ok()?.len() {
                    0 => Some(fs::read_dir(files).ok()?.count() as u64),
                    n => Some(n),
                }
            })
            .max()
    }

    pub fn check() -> Option<bool> {
        if !has_nvidia_driver() {
            return None;
        }
        let (open, limit) = (page_files().unwrap_or(0), limit());
        let due = super::restart_due(open, limit);
        if due {
            tracing::warn!(open, limit, "the page has almost all files open that it may");
        } else {
            tracing::debug!(open, limit, "files the page has open");
        }
        Some(due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_it_in_good_time() {
        assert!(!restart_due(150, 1024));
        assert!(!restart_due(799, 1000));
        assert!(restart_due(800, 1000));
        assert!(!restart_due(800, 1_048_576));
        assert!(restart_due(900_000, 1_048_576));
        assert!(!restart_due(5000, u64::MAX));
    }
}
