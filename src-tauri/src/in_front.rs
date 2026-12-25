//! Whether the app's window is the one the pilot works in. Motors turn in a
//! motor test only while it is (ADR 0033).

use tauri::{Runtime, WebviewWindow};

/// `false` while the window is minimised, another window is active or the
/// screen is locked, and when the system doesn't answer.
pub fn in_front<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    is_active(window) && window.is_minimized().is_ok_and(|minimized| !minimized)
}

#[cfg(not(windows))]
fn is_active<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    window.is_focused().unwrap_or(false)
}

/// Asks Windows itself. Tauri's `is_focused` answers for the outer window
/// only, and that has no focus while the pilot works in the page inside it.
#[cfg(windows)]
fn is_active<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    use winsafe::prelude::Handle as _;
    let Ok(own) = window.hwnd() else { return false };
    // No window at all is in front while the screen is locked.
    winsafe::HWND::GetForegroundWindow().is_some_and(|front| front.ptr() == own.0)
}
