# Architecture Decision Records

One file per decision: `NNNN-short-title.md`, with the sections Status, Context, Decision, Consequences and References.
To change a decision, add a new ADR that supersedes the old one; don't edit an accepted ADR.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-rust-core.md) | Rust core instead of a Python sidecar or TypeScript MAVLink | Accepted; licensing, see 0030 |
| [0002](0002-typescript-and-generated-types.md) | TypeScript frontend with types generated from Rust | Accepted |
| [0003](0003-maps-and-tile-licensing.md) | MapLibre GL and tile sources allowed in a distributed app | Accepted; offline maps, see 0019; user agent, see 0018 |
| [0004](0004-ui-kit.md) | Tailwind 4 tokens + Reka UI instead of daisyUI | Accepted |
| [0005](0005-emergency-stop.md) | Emergency-stop semantics on ArduPilot | Accepted |
| [0006](0006-missions.md) | Mission transfers, verification and starting a mission | Accepted |
| [0007](0007-parameter-writes-and-metadata.md) | Parameter writes and parameter metadata | Accepted; roll/pitch pairs, see 0013; OSD places, see 0014 |
| [0008](0008-settings-structure.md) | Settings structure: Flight Controller and Sensors sub-pages | Accepted; Preferences sub-pages, see 0019 |
| [0009](0009-motor-test.md) | Motor test | Accepted; run style replaced by 0010 |
| [0010](0010-motor-test-hold.md) | Motor test: held sliders with a keep-alive | Accepted |
| [0011](0011-motor-mapping.md) | Guided motor mapping | Accepted |
| [0012](0012-calibration.md) | Accelerometer, level and compass calibration | Accepted |
| [0013](0013-initial-tune.md) | Starting values for a new multicopter, and Lock Roll/Pitch | Accepted |
| [0014](0014-osd-editor.md) | OSD editor: fonts, writing on drop, and the parameter menus | Accepted |
| [0015](0015-logs.md) | Logs: download, reading, and the log view | Accepted |
| [0016](0016-file-browser.md) | File browser over MAVFTP | Accepted |
| [0017](0017-firmware.md) | Firmware: ArduPilot's list, checks and flashing over USB | Accepted |
| [0018](0018-name-and-app-id.md) | The name DroneSail GCS and its app ID | Accepted |
| [0019](0019-offline-maps.md) | Offline maps | Accepted |
| [0020](0020-full-speed-while-connected.md) | Full speed in the background while connected | Accepted |
| [0021](0021-upload-corrections.md) | Upload corrections for ArduPilot (amends 0006) | Accepted |
| [0022](0022-logs-over-slow-links.md) | Logs over slow links (amends 0015) | Accepted |
| [0023](0023-stop-on-a-late-noticed-reboot.md) | A motor stop when a reboot is noticed late (amends 0010) | Accepted |
| [0024](0024-stop-while-a-motor-may-run.md) | Stop works for as long as a motor may run (amends 0010) | Accepted |
| [0025](0025-motor-tests-over-a-lossy-radio.md) | Motor tests over a lossy radio (amends 0010) | Accepted |
| [0026](0026-e-stop-after-the-hold.md) | The E-stop is sent after the hold, with no question (amends 0005) | Accepted |
| [0027](0027-full-speed-while-flashing.md) | Full speed in the background while flashing (extends 0020) | Accepted |
| [0028](0028-disarmed-check-before-a-write.md) | Without the hold, a setting goes only to a vehicle that is disarmed right now (amends 0007, 0014) | Accepted |
| [0029](0029-first-setup-guide.md) | First setup: step states, confirmations and reviewed writes (extends 0013) | Accepted |
| [0030](0030-gpl-licence.md) | GPL-3.0-or-later, and which licences may go into the app (replaces the licensing part of 0001) | Accepted |
| [0031](0031-safety-notice-and-bug-reports.md) | Safety notice at the first start, and bug reports | Accepted |
| [0032](0032-installers.md) | Installers and the systems they are for | Accepted |
| [0033](0033-motors-stop-when-not-in-front.md) | Motors turn only while the app is in front (amends 0010) | Accepted |
| [0034](0034-nvidia-on-linux.md) | More open files with NVIDIA's driver on Linux | Accepted |
| [0035](0035-updates-in-the-app.md) | Updates from inside the app | Accepted |
| [0036](0036-releases.md) | Releases: built by GitHub, signed apart, published by hand | Accepted |
