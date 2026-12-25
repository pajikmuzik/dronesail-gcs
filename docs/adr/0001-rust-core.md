# ADR 0001 — Rust core instead of a Python sidecar or TypeScript MAVLink

- **Status:** Accepted (2026-12-11); the licensing part is replaced by [0030](0030-gpl-licence.md)

## Context
The app is a public desktop product on Tauri 2 (macOS and Windows first) that needs:
- serial/USB access, including firmware flashing;
- several concurrent links;
- reliable timers for the GCS heartbeat and command retries;
- a single installer per OS;
- no network listener by default.

Options considered:
1. **Rust core inside the Tauri process.** Uses tokio and the `mavlink` crate.
2. **Python sidecar.** pymavlink, bundled with PyInstaller.
3. **TypeScript MAVLink in the webview.**

## Decision
Option 1: a Rust core in three crates (`gcs-proto`, `gcs-core`, `gcs-types`). It uses the `mavlink` crate with the ardupilotmega dialect and MAVLink 2.

**Update (M1):** the crate moved on while the plan was written. M1 pins `mavlink` **0.21.0** with `default-features = false` and the features `std`, `dialect-ardupilotmega` and `mav2-message-extensions`:
- `mav2-message-extensions` is required: without it the generated structs drop MAVLink 2 extension fields (for example `STATUSTEXT.id/chunk_seq`, `COMMAND_ACK.progress`), which ArduPilot sends.
- The crate's own transports are not used. `gcs-proto` does its own framing (`FrameSplitter`) so it can count CRC errors, keep the raw bytes for `.tlog` and de-duplication, and reject the crate's non-standard `IFLAG_SYSID32` flag; the crate only encodes and decodes payloads.
- 0.21 needs Rust **1.88**, so the workspace's `rust-version` is 1.88.

## Consequences
**Advantages:**
- one native binary per OS;
- native serial access via the `serialport` crate;
- real concurrency;
- fast log parsing;
- IPC stays inside Tauri, so there is no localhost port.

**Costs:**
- Rust takes longer to learn than Python. Mitigations:
  - small modules, each with a pure state machine plus a thin async driver;
  - doc comments that explain the MAVLink behaviour;
  - a test next to every state machine, written so it reads like a spec.
- pymavlink's helpers (mode maps, mission and parameter loaders) have to be re-implemented.

**Why not the alternatives:**
- **Python sidecar:** PyInstaller plus notarizing a sidecar on macOS is fragile; it adds a second process and an IPC channel to secure; pymavlink is LGPL-3.0.
- **TypeScript in the webview:** the webview cannot open serial ports or raw UDP, so Rust plugins would be needed anyway. macOS also slows down timers in hidden or occluded webviews, which would stall the heartbeat and command retries.

**Licensing:** only permissive dependencies (MIT, Apache-2.0, BSD, ISC, MPL-2.0 file-level) are used, so the project can be open-sourced later. GPL projects (Mission Planner, MAVProxy, APM Planner 2) are used as behaviour references only. No code is copied from them.

**`serialport` (MPL-2.0), added in M1.** Serial I/O uses `tokio-serial` 5.5 (MIT), which depends on `serialport` (MPL-2.0). MPL-2.0 is a file-level copyleft: it only obliges us to publish changes to `serialport`'s own files, and we use it unmodified from crates.io. Writing our own serial layer for macOS, Windows and Linux would be a large, risky detour. On Linux it needs `libudev` (`libudev-dev` to build).

## References
- mavlink crate 0.21 (features, dialects, MAVLink 2 extensions): https://docs.rs/crate/mavlink/0.21.0/source/Cargo.toml
- tokio-serial / serialport: https://docs.rs/tokio-serial/5.5, https://github.com/serialport/serialport-rs (MPL-2.0)
- Tauri 2 IPC channels: https://v2.tauri.app/develop/calling-frontend/#channels
