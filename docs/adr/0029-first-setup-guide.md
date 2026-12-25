# ADR 0029: The first setup guide shows only what the drone proves, and writes only what the pilot reviewed

- **Status:** Accepted (2026-12-24). Extends ADR 0013.

## Context
A guide with ticked steps is easy to trust. If a step says "done" because a page was opened, or because it was done on another drone, a pilot may fly a drone that isn't set up. Some things the drone can show (stored accelerometer offsets), and some only the pilot can judge (whether motor 1 is front right).

## Decision
- **States come from the vehicle.** `stepState.ts` works them out from parameters and telemetry each time; nothing stores "step done". Missing or old data gives "Unknown", never "Done". A parameter list from before a restart counts as old until the new one is read.
- **A stored level trim proves nothing.** It may be from before `AHRS_ORIENTATION` was corrected, so the pilot confirms the level.
- **What only the pilot can judge is confirmed by the pilot.** The confirmation keeps the values it was given for. It counts only while the vehicle has exactly those values, so a change made anywhere, also by another program, takes it back.
- **Confirmations belong to one flight controller**, by the unique ID in `AUTOPILOT_VERSION` (`uid2`, or `uid` on older firmware). They stay on this computer. Without an ID they last until the board restarts or the app closes. After a restart the ID is asked for again, because another board may answer behind the same radio. It is also asked for after a silence of 5 s or more: a board that was on for longer than the first one shows no restart. Another ID counts as a restart. Only the autopilot's own answer counts, not a camera's with the same system ID.
- **Several values are written only after a review**: old and new side by side, a tick for each, one Write. Disarmed only, checked before every value; each value is read back; the first failure stops the rest. It is the code of the starting values card (ADR 0013), now shared.
- **For the first flight every failsafe is set to Land**: `FS_THR_ENABLE` = 3, `FS_GCS_ENABLE` = 5, `BATT_FS_LOW_ACT` and `BATT_FS_CRT_ACT` = 1, `FS_EKF_ACTION` = 1. A drone that already has 3 for the last one (Land from every mode) keeps it. By default `FS_OPTIONS` = 16, so a lost ground station changes nothing in modes the pilot flies (`ArduCopter/events.cpp`, `GCS_CONTINUE_IF_PILOT_CONTROL`); the guide says so. Its review offers `FS_OPTIONS` with only that bit cleared, and the row starts unticked: with it, losing the app also lands a drone the pilot is flying.
- **The step is not done while `FS_OPTIONS` keeps the drone flying.** Bits 0 to 2 make it fly on in Auto, or in Guided and Follow (`FailsafeOption` in `ArduCopter/Copter.h`, `events.cpp`). The step names those modes and asks the pilot. The review offers to clear them in one row that starts unticked and keeps every other option. Once they are clear, the same row offers the choice for modes the pilot flies: one choice at a time, so a tick never does two things.
- **Only voltages count as battery limits.** The limits in mAh act only with a current sensor (`AP_BattMonitor_Backend::check_failsafe_types`), and the parameters don't show for every monitor whether it has one.
- **The app never starts an ESC calibration.** It describes ArduPilot's steps, and only for PWM and OneShot ESCs. `ESC_CALIBRATION` = 3 gives full throttle for 5 s at the next start (`ArduCopter/esc_calibration.cpp`), and no check for DShot was found there.
- **Switches:** ArmDisarm (153) and Motor Emergency Stop (31) on two channels, or 165 when both are on one. With 165, low stops the motors at once, middle only releases the stop, and high releases it and arms; low does not disarm (`RC_Channel.cpp`, `ARM_EMERGENCY_STOP`). The guide says so in these words.
- **Helicopters get no steps**, only a note.

### The QuickTune script (part C)
- **Only the Rust part downloads and sends it.** The web part says "install" and "replace" and gets back a result; it never handles an address, a path or the file. The address is fixed: `raw.githubusercontent.com/ArduPilot/ardupilot`, the release tag, `libraries/AP_Scripting/applets/VTOL-quicktune.lua`, HTTPS only.
- **The tag matches the drone's release.** A development build gets the newest release the app knows of its series, or else the newest of all, and the page says so. Older than 4.5: no script.
- **The app knows the SHA-256 of the script in 4.5.0 to 4.5.7, 4.6.0 to 4.6.3 and 4.7.0 to 4.7.3** and refuses anything else for them. For a newer release it checks size and content only, and says that it was not tested.
- **Nothing on the card is replaced without a question.** An upload that was cut off also leaves a file, so the question names both cases.
- **It goes on where it stopped.** Turn on scripting and reboot, store, restart scripts, enable: each part looks at the drone first and is skipped if it is done. Disarmed only, checked before each part. If another board, other firmware or a restart shows up during the download, nothing is sent.
- **The script counts as running only when it says so** ("Quicktune for multicopter loaded") and no script error ("Lua: …", critical) came. Its parameters prove nothing: they stay in the list after the script died. After a failure here the pilot can start the same file again or replace it.
- **Replacing a script that ran needs a reboot.** ArduPilot frees its parameter table only then, and can't enlarge it (`AP_Param::add_table`). In the simulator the 4.7.3 script over a running 4.5.7 one stopped with "could not add param table", and loaded after a reboot. Every reboot is named in the question before it.
- **Three positions set `QUIK_AUTO_SAVE` to 0.** The script saves by itself after that time with either kind of switch, so a value left from a two-position switch would save a tune that the pilot wanted to put back.
- **Too little script memory is named.** The default `SCR_HEAP_SIZE` depends on the board's memory class: 43, 100 or 200 KiB (`AP_Scripting.cpp`). In the simulator the 4.7.3 script loaded with 65000 bytes and more, but not with 44032 (43 KiB). It then says "Insufficent memory loading" (`lua_scripts.cpp`), and **the pre-arm check refuses to arm** until the memory is raised or the script removed. The app does not change `SCR_HEAP_SIZE` itself: how much is free depends on the board.

### Following a tune (part D)
- **The panel in Live only shows.** The pilot starts, stops and saves with the transmitter. It reads the script's `STATUSTEXT` messages (`VTOL-quicktune.lua`, 4.5.7 to 4.7.3), because there is no other source, and shows the age of the last one: the script is silent between them, and a radio can lose any.
- **It doesn't guess a result.** After a landing without "saved" or "reverted" it says "Not confirmed", also after the drone is armed again. "Must be flying to tune", which comes every 5 s after a landing with the switch on "tune", doesn't replace a result.
- **A script that failed is not "put back".** The gains of a tune stay active in memory when the script dies, so the panel says to land and restart.
- **The gains from before are the app's own list at the moment a tune begins.** The script changes gains in memory only, and ArduPilot reports a parameter when it is saved (`AP_Param::save_sync`), so the list still has the old values; the simulator test checks this. If the app did not hear the start, or read the list during a tune, it says that it doesn't know them. For several tunes without a read in between, they are the ones from before the first. The gains from after are read from the drone again on the ground. The last result is kept until the app closes, unless the drone says that this tune was put back.
- **Messages belong to one flight controller.** When another board answers under the same system ID, what was said before is dropped.

## Consequences
- A value written back to what it was makes an earlier confirmation count again. That is right: it was given for exactly that value.
- A physical change (two motor wires swapped) changes no value, so the app can't notice it. The step before the first flight asks to check the motors again after any work on the drone.
- When ArduPilot publishes a new release, its hash has to be added to `quicktune.rs`; until then the page says "not tested".
- The failsafe values were flown in the simulator (4.8.0-dev, 20 m, Loiter). The drone changed to Land after 1.0 s without the radio, 8.2 s without a position, 10.2 s with a low battery and 10.2 s without the app (`FS_OPTIONS` 0), and then landed and disarmed. With `FS_OPTIONS` 16 it stayed in Loiter without the app, as the guide says. In Guided, without the radio, it flew on with `FS_OPTIONS` 20 and landed with 16, the value the guide offers.
- QuickTune was flown in the simulator only (4.8.0-dev).
- CAN, PWM, tricopter and coaxial setups are tested in the simulator or with made-up data only.
