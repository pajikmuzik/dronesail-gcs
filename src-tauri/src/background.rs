//! Keeps the app at full speed while a link is in use (ADR 0020) or a board
//! is being flashed (ADR 0027).
//!
//! macOS slows an app down that is left in the background ("App Nap"): with
//! other programs busy, the core then got no processor time for many
//! seconds. It sent no heartbeats and reported a lost link although the
//! cable was in. A flash closes the links, but needs the time just as much: a
//! bootloader waits only a few seconds for it.

use gcs_core::GcsHandle;
use gcs_types::FlashStatus;
#[cfg(any(target_os = "macos", test))]
use gcs_types::LinkState;
use tokio::sync::watch;

/// Whether any link is open or being opened. A link that waits to reconnect
/// counts: it must come back at once.
#[cfg(any(target_os = "macos", test))]
fn any_in_use(links: impl IntoIterator<Item = LinkState>) -> bool {
    links.into_iter().any(|state| state != LinkState::Disconnected)
}

/// Whether the app must not be slowed down. A flash or test run counts from
/// its start to its end, the wait for the board included.
#[cfg(any(target_os = "macos", test))]
fn full_speed(links: impl IntoIterator<Item = LinkState>, flash: &FlashStatus) -> bool {
    matches!(flash, FlashStatus::Running { .. }) || any_in_use(links)
}

/// Asks the system not to slow the app down while a link is in use or a
/// board is being flashed.
#[cfg(target_os = "macos")]
pub fn spawn(gcs: &GcsHandle, mut flash: watch::Receiver<FlashStatus>) {
    let mut snapshots = gcs.subscribe();
    // A thread of its own: the system's token can't move between threads.
    let spawned = std::thread::Builder::new()
        .name("background".into())
        .spawn(move || {
            let mut activity = None;
            loop {
                let wanted = full_speed(
                    snapshots.borrow_and_update().links.iter().map(|l| l.state),
                    &flash.borrow_and_update(),
                );
                if wanted != activity.is_some() {
                    activity = wanted.then(Activity::begin);
                    tracing::info!(active = wanted, "full speed in the background");
                }
                let changed = tauri::async_runtime::block_on(async {
                    tokio::select! {
                        changed = snapshots.changed() => changed,
                        changed = flash.changed() => changed,
                    }
                });
                if changed.is_err() {
                    return;
                }
            }
        });
    if let Err(err) = spawned {
        tracing::error!(%err, "the system may slow the app down in the background");
    }
}

/// Only macOS is known to need this.
#[cfg(not(target_os = "macos"))]
pub fn spawn(_gcs: &GcsHandle, _flash: watch::Receiver<FlashStatus>) {}

/// A running activity. Dropping it ends it: "If the object is deallocated
/// before the -endActivity: call, the activity will be automatically ended"
/// (`NSProcessInfo.h`).
#[cfg(target_os = "macos")]
struct Activity {
    _token: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
}

#[cfg(target_os = "macos")]
impl Activity {
    fn begin() -> Self {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        // The computer may still go to sleep when nobody uses it.
        let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep;
        // Without a pool, this thread would keep a second reference for ever,
        // and dropping the token would not end the activity.
        objc2::rc::autoreleasepool(|_| Self {
            _token: NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                options,
                &NSString::from_str("Connected to a vehicle or flashing a board"),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_but_disconnected_counts() {
        use LinkState::*;
        assert!(!any_in_use([]));
        assert!(!any_in_use([Disconnected, Disconnected]));
        for state in [Connecting, AwaitingHeartbeat, Connected, LinkLost, Reconnecting] {
            assert!(any_in_use([Disconnected, state]), "{state:?}");
        }
    }

    #[test]
    fn a_flash_counts_without_any_link() {
        use gcs_types::FlashStage;
        let running = |stage, replug| FlashStatus::Running {
            dry_run: true,
            stage,
            percent: None,
            replug,
            board: None,
            can_cancel: true,
        };
        assert!(full_speed([], &running(FlashStage::WaitingForBoard, true)));
        assert!(full_speed(
            [LinkState::Disconnected],
            &running(FlashStage::Writing, false)
        ));
        for over in [FlashStatus::Idle, FlashStatus::Cancelled] {
            assert!(!full_speed([], &over));
            assert!(full_speed([LinkState::Connected], &over));
        }
    }
}
