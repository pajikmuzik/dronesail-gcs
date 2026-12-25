# ADR 0012 — Accelerometer, level and compass calibration

- **Status:** Accepted (2026-12-22, maintainer started M4.R5 and chose the four behaviours marked *maintainer* below). Checked against ArduPilot master d0846bf (`AP_AccelCal.cpp`, `AP_InertialSensor.cpp`, `AP_Compass_Calibration.cpp`, `GCS_MAVLink/GCS_Common.cpp`) and in SITL (`sitl_calibration`, with ArduPilot's own calibration frame, which the test turns through the poses).

## Context
A wrong calibration can make a vehicle fly away or refuse to arm. ArduPilot's three calibrations behave differently:
- **Accelerometer** (`MAV_CMD_PREFLIGHT_CALIBRATION`, param5 = 1): the vehicle measures its gyros, then asks for six poses one after another, with `MAV_CMD_ACCELCAL_VEHICLE_POS` sent *to* the GCS every second. The GCS sends the same command back once the vehicle lies that way. **There is no command to cancel it**: only arming or a reboot ends it. Success is stored at once, a failure is not; both need a reboot.
- **Level** (param5 = 2): the present attitude is stored as level at once (`AHRS_TRIM_X/Y`), with nothing to review.
- **Compass** (`MAV_CMD_DO_START_MAG_CAL`): each compass reports its progress and then its result, again and again, until `MAV_CMD_DO_ACCEPT_MAG_CAL` stores it or `MAV_CMD_DO_CANCEL_MAG_CAL` drops it. After either the vehicle says nothing more. Once one was started, even if cancelled, the vehicle does not arm before a reboot.
- `PREFLIGHT_CALIBRATION` is refused while armed.

## Decision
- **Disarmed only**, checked in the core as well as on the page. No motor test starts while a calibration runs or its start is unanswered, and one calibration runs at a time.
- **Nothing is sent twice.** Starts, and "In position", go out once and are never resent: a second one could start again or confirm the next pose. A start waits long enough for the gyros.
- **Compass: review, then Save** *(maintainer)*. Autosave and automatic retry stay off. The table shows each compass's fit, its stored and its new offsets, and an orientation that looks wrong. Save stores the compasses that succeeded and drops the failed ones; Discard drops all.
- **Save needs fresh results.** ArduPilot answers a save of nothing with "accepted". So results not repeated for 5 s (another ground station dropped them, the vehicle rebooted unseen) cannot be saved, and a save never crosses a cancel.
- **Accelerometer: Stop offers a reboot** *(maintainer)*, since there is no cancel. It says so, and the stored calibration comes back.
- **Level asks first** *(maintainer)*, then shows the angles before and after.
- **Leaving the page with a calibration unfinished asks** *(maintainer)*: stay, keep it running, or stop it. The core follows the calibration either way, so it is there again when the pilot comes back.
- **No reboot by itself.** After a success it is offered, behind a confirm.
- **The vehicle is the source of truth.** The state comes from its messages, so it is right after the app restarts. After 10 s of silence a running calibration counts as lost and a new one may start.
- **Dialogs belong to one vehicle:** a confirm dialog in Settings closes when another vehicle becomes active.

## Not offered
The one-position accelerometer calibration (less accurate), the compass calibration from a known heading (for vehicles too large to turn), temperature calibration, and picking single compasses.

## Consequences
- The parameter list is read again by itself after a reboot, and when a sensor type goes from or to "none" (ArduPilot hides the parameters of a sensor that is off). Never while armed.
- After 10 s of silence a motor test is possible again too, although the vehicle may still wait for a pose. The motor test has its own unlock with "propellers removed" (ADR 0009, 0010).
- Not tested on a real vehicle yet.
- Changing these steps needs the maintainer's approval (a safety-affecting change).
