//! How long the app took to start, written to the log file once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::State;

/// When the program began, before Tauri was set up.
#[derive(Debug)]
pub struct StartTime {
    pub at: SystemTime,
    /// A page that is loaded again reports again; that is no start.
    reported: AtomicBool,
}

impl StartTime {
    pub fn now() -> Self {
        Self::at(SystemTime::now())
    }

    fn at(at: SystemTime) -> Self {
        Self {
            at,
            reported: AtomicBool::new(false),
        }
    }

    fn first_report(&self) -> bool {
        !self.reported.swap(true, Ordering::Relaxed)
    }

    /// Milliseconds from the program's beginning to a time in the page's clock.
    fn until(&self, unix_ms: f64) -> Option<u64> {
        let at = UNIX_EPOCH + Duration::try_from_secs_f64(unix_ms / 1000.0).ok()?;
        let took = at.duration_since(self.at).ok()?;
        u64::try_from(took.as_millis()).ok()
    }
}

/// The page tells when it began to load, when it was first on screen, and
/// when the map was ready (`None`: it could not start). All in Unix time.
#[tauri::command]
pub fn report_start(
    start: State<'_, StartTime>,
    page_unix_ms: f64,
    shown_unix_ms: f64,
    map_unix_ms: Option<f64>,
) {
    if !start.first_report() {
        return;
    }
    tracing::info!(
        page_ms = start.until(page_unix_ms),
        shown_ms = start.until(shown_unix_ms),
        map_ms = map_unix_ms.and_then(|at| start.until(at)),
        "start finished"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_the_beginning_of_the_program() {
        let start = StartTime::at(UNIX_EPOCH + Duration::from_millis(1_000_000));
        assert_eq!(start.until(1_000_850.4), Some(850));
        // The clock was set back meanwhile, or the page sent nonsense.
        assert_eq!(start.until(999_000.0), None);
        assert_eq!(start.until(f64::NAN), None);
        assert!(start.first_report());
        assert!(!start.first_report());
    }
}
