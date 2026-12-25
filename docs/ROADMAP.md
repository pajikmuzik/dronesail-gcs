# Roadmap

DroneSail GCS is a desktop ground control station for [ArduPilot](https://ardupilot.org) that is calm to look at, works with touch, and never shows a value it doesn't know. Work goes milestone by milestone. This page says what is done, what comes next and what is left out. It is a plan, not a promise.

Ideas and wishes are welcome as GitHub issues.

## Done

The code and the [decisions](adr/README.md) use these numbers.

| | Milestone | Content |
|---|---|---|
| M0 | Foundation | App shell, UI kit, settings, CI |
| M1 | Connection | Serial, UDP and TCP links, several at once, recording to `.tlog` |
| M2 | Live | Map, horizon, tiles, flight actions, emergency stop |
| M3 | Plan | Missions, fences and rally points, plan files |
| M4 | Settings | Parameters, sensor health, and all pages under Flight Controller and Sensors (M4.R1 to M4.R7): motor test, guided motor mapping, calibration, starting values, OSD editor |
| M5 | Logs | Download from the vehicle, log view with plots and track; M5.1: files on the vehicle |
| M6 | Firmware | ArduPilot's firmware list and flashing over USB (experimental) |
| M7 | Polish | Name, offline maps, first-start guide, user guide, speed |
| M7.1 | Tests on a real drone | On a bench, see [What was tested](user/tested.md) |
| M7.2 | First setup | A guide through the first setup of a multicopter, with QuickTune |

## Now: M8, going public

- Licence GPL-3.0-or-later, a list of all third-party packages, and a check that rejects licences that don't fit
- A safety notice at the first start
- **Report a bug** in Settings
- README and user guide with pictures, contributing guide, code of conduct, security policy

## Next: M9, first alpha release

- Installers for macOS (Apple Silicon), Windows and Linux (64-bit), with checksums
- Updates from inside the app. Never offered or installed while a vehicle is armed, a board is being flashed, or a calibration, motor test or transfer is running. The check at start can be turned off
- An install guide. The installers won't be signed with a paid Apple or Windows certificate yet, so both systems will show a warning

## Later

Designed, not built, and without a date:

- [Video](design/video.md)
- [Gimbal and camera](design/gimbal-camera.md)
- [Joystick](design/joystick.md)

## Not planned for the alpha

Paid Apple or Windows signing, Intel Macs, app stores, and languages other than English.

## What every milestone has to pass

- All [checks](CONTRIBUTING.md#checks) are green, on every system CI runs.
- What talks to the vehicle is tested in ArduPilot's simulator first, then on a real drone, as in [Testing on a real drone](DRONE_TESTING.md). What can't be tried on a real vehicle is named in [What was tested](user/tested.md).
- Every dangerous action asks or must be held, and shows its result.
- No new contact to a server, unless the user turns it on or starts it. The one planned exception is the update check.
