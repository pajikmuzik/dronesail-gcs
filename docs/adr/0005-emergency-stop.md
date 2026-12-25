# ADR 0005 — Emergency-stop semantics on ArduPilot

- **Status:** Accepted (2026-12-11). Implementation details are verified against ArduPilot source before M2.

## Context
The Live view has an "Emergency Stop" action. ArduPilot has no single, vehicle-independent "kill" MAVLink command. The candidates:
- **Force disarm:** `MAV_CMD_COMPONENT_ARM_DISARM` with param1 = 0 and param2 = 21196. This disarms even in flight. On a multicopter the motors stop at once and the vehicle falls.
- **`MAV_CMD_DO_FLIGHTTERMINATION`:** behaviour depends on the vehicle and its configuration (Plane's AFS/termination settings).
- **"Motor Emergency Stop" auxiliary function, triggered over MAVLink:** it can be released again, but support and behaviour vary by firmware version.

## Decision
- **The E-stop is force disarm.**
  - It works only while the vehicle is reported armed. *(Amended 2026-12-11: shown disabled, not hidden, while disarmed; see below.)*
  - It is separate from the normal Arm/Disarm control.
  - It is styled as the only "critical" action in the UI.
- **Confirmation flow:**
  1. Hold-to-confirm (≈ 1.5 s).
  2. A second dialog explains the effect for the current vehicle type and asks for a final confirm.
  3. The result is shown from `COMMAND_ACK` and from the next HEARTBEAT armed flag.
- **Wording per vehicle type:**
  - Copter/Heli: "Motors stop immediately. The vehicle will fall."
  - Plane: labelled **"Disarm – aircraft will glide or fall"**. Flight Termination is a separate action under an "Advanced" menu, with its own explanation that depends on configuration.
  - QuadPlane: as Plane, plus "VTOL motors stop".
  - Rover/Boat: "Motors stop; the vehicle coasts to a halt."
- **Force-arm** (param2 = 2989) is a separate, clearly marked action with its own confirmation. It is never a fallback when a normal arm fails.

## Consequences
- The behaviour is predictable and consistent across vehicle types. The cost of a mistaken press is high, which is why there are two confirmation steps.
- Changing this behaviour requires a new ADR and the maintainer's approval (a safety-affecting change).

## Amendment 2026-12-11: placement is the pilot's choice
- The maintainer decided that every Actions item, Arm/Disarm and the E-stop included, is customisable: the pilot may remove it from the Live grid or move it.
- What does **not** change: the force-disarm command, the hold (1.5 s) and the per-vehicle confirmation dialog, that it works only while the vehicle is armed, and the separate force-arm.
- Changed with it: while disarmed the E-stop is shown **disabled** instead of hidden. A hidden item left an empty cell wherever the pilot placed it; disabled keeps the grid whole, nothing moves when the vehicle arms, and it still cannot be triggered.
- Safeguards:
  - every vehicle family's default grid contains Arm and the E-stop;
  - the layout editor shows a warning while the E-stop (or Arm) is not on the grid, explaining what is lost;
  - in the grid the labels are short so every cell stays one size: "Hold: E-stop", and for Plane/QuadPlane "Hold: disarm – glide or fall"; the confirmation dialog still gives the full per-vehicle effect;
  - lists saved before this change get Arm, the mode list and the E-stop put back where they were, so an upgrade never removes them (`LiveLayout.actions_version`).

## Amendment 2026-12-22: the stop stays with its vehicle
- Before, a confirm went to whichever vehicle was active at that moment. If another one became active while a dialog was open (the vehicle with the lowest system id is the active one), the command reached the wrong vehicle.
- The E-stop now belongs to the vehicle that was active when its button was pressed, through the hold and the dialog. The dialog stays open, keeps that vehicle's effect text, and says when that vehicle is no longer the one shown. Closing it would lose the stop in an emergency, since the Live view only offers the active vehicle.
- Everything else (arm, disarm, force-arm, reboot, takeoff and the other values, "Fly here", writing a plan to an armed vehicle) closes instead, a hold starts over, and nothing is sent.
- The Arm/Disarm dialog also closes when the armed state changes while it is open. Before, it turned into the opposite question: confirming "Disarm" just after the vehicle disarmed itself on landing would have armed it.

## Implementation (M2)
- `gcs-core::actions` builds the command; the E-stop is `COMPONENT_ARM_DISARM` with p1 = 0, p2 = 21196 (`FORCE_DISARM_MAGIC`), sent as `COMMAND_LONG` and retried with an incremented confirmation field; an unanswered E-stop is reported as "no answer", never as success.
- The UI shows the E-stop disabled while disarmed (until the amendment above it was hidden with its space kept), enabled only while armed, needs a 1.5 s hold, then a dialog with the per-vehicle text (`flight.estop.effect.*`). Covered by `ActionsPanel.spec.ts`.

## References (verified 2026-12-11 against ArduPilot d0846bf)
- MAVLink `MAV_CMD_COMPONENT_ARM_DISARM`: https://mavlink.io/en/messages/common.html#MAV_CMD_COMPONENT_ARM_DISARM
- Magic values: `libraries/GCS_MAVLink/GCS.h` (`magic_force_arm_value` 2989, `magic_force_arm_disarm_value` 21196; the MAVLink spec defines only 21196, ArduPilot also takes 2989 for force arm) and their handling in `GCS_MAVLINK::handle_command_component_arm_disarm` (`libraries/GCS_MAVLink/GCS_Common.cpp`): https://github.com/ArduPilot/ardupilot/blob/master/libraries/GCS_MAVLink/GCS_Common.cpp
- Arm/disarm STATUSTEXT ("Arming motors" / "Throttle armed", suppressed by `ARMING_OPTIONS`): `AP_Arming::send_arm_disarm_statustext` in `libraries/AP_Arming/AP_Arming.cpp`.
