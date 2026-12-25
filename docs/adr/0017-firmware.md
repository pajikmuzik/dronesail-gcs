# ADR 0017 — Firmware: ArduPilot's list, checks and flashing over USB

- **Status:** Accepted (2026-12-22, maintainer started M6 and chose the points marked *maintainer* below). Checked against ArduPilot master d0846bf (`Tools/AP_Bootloader/bl_protocol.cpp`, `Tools/scripts/uploader.py`, `libraries/GCS_MAVLink/GCS_Common.cpp`) and against the published list and files. Not yet tried on a real board.

## Context
ArduPilot publishes its firmware on firmware.ardupilot.org, with a list (`manifest.json.gz`) of every board, vehicle and version. A flight controller takes new firmware over USB from its bootloader, a small program that starts first and that a flash does not touch.

The plan asks to "verify the checksum". **ArduPilot publishes none**, neither in the list nor beside the files. Other checks have to take its place.

A flash that breaks off leaves a board without firmware until it is flashed again.

## Decision

### Checks at each step *(maintainer)*
- **Download:** only over HTTPS from firmware.ardupilot.org, without redirects, and only files that are in the list.
- **File:** the `.apj` must unpack to exactly the size it states. A listed file must also have the board ID, size and git version that the list gives. A file from disk has no list entry to compare with.
- **Board:** the bootloader says which board it is and how much fits. **If the board ID differs from the file's, the app always refuses; there is no override.** The official uploader lets a few pairs through as compatible (such as AUAV X2.1 with ID 33 and firmware for ID 9); this app does not.
- **After writing:** the board's own CRC of its flash must match the file, or the flash counts as failed. Only then is the new firmware started. The start command also writes the bytes kept back until then, so **a start the board doesn't confirm counts as a failure too**: the page says to replug the board, and to flash it again if it doesn't start.

### Confirming *(maintainer)*
1. The first step shows which build the firmware is (`CubeOrangePlus-bdshot`, not just its board number), the port, the old and the new firmware, and what can go wrong.
2. The second needs a tick for "propellers off, flight battery unplugged, USB cable stays in", then a 3 s hold.

The dialog closes if the board, the file or the vehicle changes under it.

- **A test run** does everything up to the erase, then starts the board again. It restarts the flight controller, so it has its own question.
- **A parameter backup is offered** *(maintainer)* in the first step when a vehicle is connected; it can be skipped. A change of vehicle type gets a warning: ArduPilot erases the parameters when their format number belongs to another vehicle.

### Getting into the bootloader *(maintainer)*
- A connected, disarmed vehicle gets `MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN` with param1 = 3. ArduPilot refuses it while armed; the app checks first, and never sends the number that forces it. The command goes out on the USB link of the board and on no other: a radio may carry another vehicle with the same system ID. A vehicle that has gone silent but was last heard armed also counts as armed.
- The answer comes just before the restart and can get lost with it, so a missing answer is no failure. A refusal is.
- If no board answers, the page asks to unplug it and plug it in. The bootloader waits only 1 to 5 s after power-up, so the ports are looked at five times a second. If the computer can't list its ports, that says nothing about which boards are new: the look is skipped, and without a first look nothing starts.
- Every USB link is closed for the flash and opened again afterwards. Telemetry radios and links to another armed vehicle stay. No serial link can be opened during a flash.

### The protocol
- The bootloader takes no erase before it was asked for its protocol, board and flash size. Once asked, it no longer starts the firmware by itself. **Whatever ends a flash before the erase therefore sends the board back to its old firmware**, also when the bootloader answers but doesn't say which board it is.
- The first 32 bytes are written last, by the start command. A flash that breaks off leaves nothing that could start by accident, and the board stays in its bootloader, ready for another try.
- Cancel works until the erase, not after.
- External flash is written first where a board has one, as the official uploader does.

### Around a flash
- One flash at a time. It goes on when the page is left or the window reloads, and a message says how it ended.
- The window does not close and the app does not quit while a board is being flashed. On macOS the app has its own Quit item for this (menu and Cmd+Q), because the built-in one ends the process at once. Quitting from the Dock, logging out or shutting down still ends the app: the board then stays in its bootloader and has to be flashed again.
- The list is cached in the app's cache folder and downloaded only when the pilot asks.

### Recovery
The page lists four steps, from the simplest: flash again, rule out the cable, go back to an older version, and restore the bootloader over DFU. DFU is only described: the app links the board's folder and ArduPilot's guide.

## Consequences
- The checks catch a damaged or mixed-up download. They can't tell a file that was replaced on ArduPilot's own server.
- Several boards share one ID (for example with and without `-bdshot`), and 149 boards share one USB ID. The app suggests a board type, the pilot decides, and the bootloader's board ID has the last word.
- Boards with an incompatible bootloader, or without USB, can't be flashed here.
- `gcs-firmware` holds the protocol without Tauri. Its tests run against a simulated bootloader that keeps the real one's rules. The bootloader's source is BSD-licensed; the uploader is GPL and was only read for its behaviour (ADR 0001).

## References
- https://firmware.ardupilot.org/
- https://ardupilot.org/dev/docs/bootloader.html
- https://ardupilot.org/copter/docs/common-loading-firmware-onto-chibios-only-boards.html
- https://mavlink.io/en/messages/common.html#MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN
