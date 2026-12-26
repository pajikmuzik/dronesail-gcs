# ADR 0033: Motors turn only while the app is in front

- **Status:** Accepted (2026-12-25, for M9). Amends [ADR 0010](0010-motor-test-hold.md).

## Context
A held motor test ran on when the window was minimised on a Windows laptop with a real drone. Until then only the page watched for that, with the browser event `visibilitychange`. The web view on Windows (WebView2) learns that it is hidden only from the program around it, and `wry` doesn't tell it when the window is minimised: in CI, `document.hidden` stays `false` there. The page kept running and renewed the test, so the core had no reason to stop it either.

A window that is only covered was never a reason to stop, on any system. But then Stop isn't in reach.

## Decision
- **A motor turns in a motor test only while the app's window is the active one.** Minimising it, working in another window or locking the screen stops every motor test, also during the guided mapping. The motor stays off until a slider is raised again.
- **The Rust side decides, not the page**, in two ways that don't need each other:
  - when the system reports that the window lost the focus, the core sends the motor test stop to every vehicle a motor may still run on, over every link (ADR 0024);
  - each start and each renewal, one every 0.3 s, is checked against the state of the window. If it isn't in front, the core sends the stop and refuses with `NotInFront`.
- **"In front" on Windows is the system's foreground window**, asked with `GetForegroundWindow`. Tauri's `is_focused` answers for the outer window, which has no focus while the pilot works in the page. The call comes from `winsafe` (MIT), because this project allows no `unsafe` code of its own. On macOS it is the key window, on Linux the active window. No answer counts as "not in front".
- The page keeps its own stop, and says why the motor stopped.

## Consequences
- A look at another program, a system message that takes the focus or a file dialog stops the motor. That is on purpose.
- With "focus follows the mouse" on Linux, moving the mouse out of the window stops it too.
- A frozen window still stops within about 1 s, because nothing renews the test (ADR 0010).
- `src-tauri/examples/in_front.rs` minimises a real window and opens another one; CI runs it on Windows, macOS and Linux. `tools/bench/sim_front.py` does it with the whole app and the simulator on macOS. A locked screen can only be tried by hand (`docs/COMPUTER_TESTING.md`, D.2); on Windows it stopped the motor of a real drone, and so did the other two.

## References
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow
- https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller#put_isvisible
- `wry` 0.58.2 `src/webview2/mod.rs`: `parent_subclass_proc`
