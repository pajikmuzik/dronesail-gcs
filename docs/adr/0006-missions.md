# ADR 0006 — Mission transfers, verification and starting a mission

- **Status:** Accepted (2026-12-11, maintainer answers to the M3 safety questions). Behaviour verified against ArduPilot d0846bf and SITL Copter, Plane and Rover.

## Context
M3 adds uploading and downloading of the mission, fence and rally lists, a "Start mission" action in Live, and opening and saving plan files. Three questions affect safety or dependencies:
1. What does "verified" mean after an upload? ArduPilot does not store every value it receives as sent.
2. When may the app send `MAV_CMD_MISSION_START`?
3. May the app write a list to an armed vehicle?

It also needs native Open and Save dialogs.

## Decision

### Transfers
- **Protocol:** `MISSION_COUNT` → `MISSION_REQUEST_INT` → `MISSION_ITEM_INT` → `MISSION_ACK` for all three list types. An empty list is sent as `MISSION_CLEAR_ALL`.
- **Retries:** the GCS resends `MISSION_COUNT` only while no request has arrived yet (1.5 s, 5 tries). After that, ArduPilot asks again for lost items itself (`MissionItemProtocol`, 8 s upload timeout). When the app gives up, it sends `MISSION_ACK` with `OPERATION_CANCELLED`.
- **One transfer per vehicle at a time.** A lost link ends the transfer with "link lost".

### Verification
After an accepted upload, the list is read back and compared.
- **Must match, or the write fails:**
  - the item count and each command;
  - the position, as the exact wire integers (degE7);
  - the altitude frame. Fence items are exempt: they have no altitude.
- **Skipped:** mission item 0, because ArduPilot replaces it with its own home.
- **Reported, not failed:** parameter differences, listed item by item as "stored differently". ArduPilot packs items:
  - Copter keeps only the hold time of a WAYPOINT;
  - Plane keeps only its pass radius and its p3;
  - unused params come back as 0;
  - rally altitudes are stored in whole metres;
  - the fence return point is stored as a position only (`AC_PolyFence_loader` writes lat/lon). The editor therefore offers no altitude for it.

### Start mission (maintainer decision: "Armed only")
- **The action:** a hold-to-confirm Actions item that sends `MAV_CMD_MISSION_START` with all params 0. It is not on the default grids; pilots add it with the actions editor.
- **Armed only, also enforced in the core:** Copter's `MISSION_START` (`GCS_MAVLink_Copter.cpp`) switches to AUTO and calls `set_auto_armed(true)` even when disarmed. Sending it while disarmed would arm the auto-start path without the pilot choosing to arm. The pilot arms separately.
- **Copter on the ground:** it refuses AUTO unless the mission starts with TAKEOFF. Plane and Rover just enter AUTO.
- **"Has a mission" is a UI check only.**
  - **Why:** `MISSION_CURRENT.total` excludes home; ArduPilot sends `num_commands - 1`. The MAVLink definition says 0 means "not supported", and ArduPilot also sends 0 for a home-only mission, so 0 is treated as unknown.
  - **The UI:** the button is disabled when the list the app last read from or wrote to the vehicle has no items beyond home. Without such a list it falls back to `total ≥ 1`, and with no usable total it is left to the vehicle, whose AUTO refuses an empty mission.

### Writing to an armed vehicle (maintainer decision: "Allow, extra confirm")
- **Allowed, with a confirmation:** a dialog names the vehicle, says it is armed and that AUTO follows the new list at once, and needs a 1.5 s hold, the same as a forced arm.
- **Disarmed vehicles:** they get no dialog.

### Files and dialogs (maintainer decision: add `tauri-plugin-dialog`)
- **How it is used:** native Open and Save dialogs, called from Rust only. Rust reads and writes the files (16 MB limit), so the webview gets no file-system permission.
- **Formats:**
  - `.waypoints`: QGC WPL 110 for the mission, fence or rally list; unset params are written as `NaN`;
  - `.plan`: QGC JSON with mission, fence and rally. TransectStyle complex items are flattened to waypoints on import, and `doJumpId` is mapped to the item number.

## Consequences
- A write can succeed with notes ("stored differently") instead of failing on values the firmware always changes. Pilots see each difference in the toast.
- The start rule is stricter than ArduPilot itself, on purpose.
- Writing to an armed vehicle is possible but always deliberate.
- Changing any of the safety rules above needs a new ADR and the maintainer's approval.

## References
- ArduPilot `libraries/GCS_MAVLink/MissionItemProtocol.cpp`, `MissionItemProtocol_Fence.cpp`, `GCS_Common.cpp` (`send_mission_current`), `libraries/AC_Fence/AC_PolyFence_loader.cpp`, `ArduCopter/GCS_MAVLink_Copter.cpp` (`handle_MAV_CMD_MISSION_START`), `libraries/AP_Mission/AP_Mission.cpp` (d0846bf).
- MAVLink mission protocol: https://mavlink.io/en/services/mission.html; `MISSION_CURRENT` in `common.xml`.
