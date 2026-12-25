# ADR 0031 — Safety notice at the first start, and bug reports

- **Status:** Accepted (2026-12-25, for M8).

## Context
The app is about to be published, so people who never spoke to its author will control real aircraft with it. They have to know what it is before they use it. They also need a way to report faults, without giving away more than they mean to.

## Decision
**Safety notice**
- It opens at every start until the pilot presses **I understand**, and before the first-run guide. Until then it has no close button, and Esc or a press beside it does nothing.
- **It never covers the emergency stop of an armed vehicle**, the same rule as for the guide: it doesn't open while a vehicle is armed, and closes at once when one arms. Closed that way it isn't accepted, and comes again at the next start. It doesn't come back right after the landing, when the pilot is still busy.
- Settings → Preferences → General opens it again; then it closes like any dialog.
- `safety_notice_accepted` in the settings keeps the answer on this computer. Whoever used an older version sees the notice once, without the guide.

**Bug reports**
- **Report a bug**, at the bottom of the Settings sidebar, opens a dialog that says reports are public and what the app's files can reveal. From there it opens the project's issue page in the browser, or the folder of the log files. **The app sends nothing by itself** and adds nothing to the address.
- `tauri-plugin-opener` (MIT or Apache-2.0) opens both. It is used from Rust only, and the two targets are fixed there (`src-tauri/src/support.rs`): the web view has no permission to open other addresses or files.
- **The log no longer contains the settings.** Every save used to write all of them, with the address of an own map source and the key in it. The log still has the actions sent to the vehicle, with the target of "Fly here", because they are needed to find faults. The dialog says so.

## Consequences
- Log files from before this version can still contain a map key.
- A changed notice isn't shown again to people who accepted the old one. If its meaning changes, it needs a new field.
- New log lines must not contain keys or the whole settings.
