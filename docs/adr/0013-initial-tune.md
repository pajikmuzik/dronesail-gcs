# ADR 0013 — Starting values for a new multicopter, and Lock Roll/Pitch

- **Status:** Accepted (2026-12-22, maintainer started M4.R6 and chose the behaviours marked *maintainer* below). Checked against ArduPilot master d0846bf (`AC_AttitudeControl_Multi.h`, `AC_AttitudeControl.h`, `AP_MotorsMulticopter.h`) and in SITL Copter (`sitl_tuning`).

## Context
A new multicopter starts with the same defaults whatever its size; several of them suit 10-inch propellers (acceleration limits 1100 and 270 deg/s², thrust expo 0.65). ArduPilot asks for a few parameters to be set from the propeller and the battery before the first flight. It publishes the method in two places: the wiki page "Setting the Aircraft Up for Tuning" gives values at a few propeller sizes, and Mission Planner's Initial Parameters page gives curves between them. The two do not agree everywhere.

## Decision

### Calculator
- **Input:** propeller diameter (3–40 in), cells in series (1–14) and battery type. The fields start empty; there is no example drone to write by mistake.
- **Values** (*d* = diameter in inches), for the parameters Mission Planner sets:

| Parameter | Value |
|---|---|
| `INS_GYRO_FILTER` | 289.22 · d^−0.838, at least 20 Hz |
| `INS_ACCEL_FILTER` | 10 Hz |
| `ATC_RAT_RLL/PIT/YAW_FLTT`, `ATC_RAT_RLL/PIT_FLTD` | half the gyro filter, at least 10 Hz |
| `ATC_RAT_RLL/PIT_FLTE`, `ATC_RAT_YAW_FLTE` | 0, 2 Hz |
| `ATC_ACC_R/P_MAX` | (−2.613267 d³ + 343.39216 d² − 15083.7121 d + 235771) / 100, at least 100 deg/s² |
| `ATC_ACC_Y_MAX` | (36000 − 900 d) / 100, at least 80 deg/s² |
| `MOT_THST_EXPO` | 0.15686 · ln d + 0.23693, at most 0.75 |
| `MOT_THST_HOVER`, `ATC_THR_MIX_MAN` | 0.2, 0.1 |
| `MOT_BAT_VOLT_MAX/MIN` | cells × full / empty voltage (LiPo 4.2/3.3, LiPo HV 4.35/3.3, Li-ion 4.1/2.8 V) |
| `BATT_LOW_VOLT`, `BATT_CRT_VOLT` | cells × (empty + 0.3 / + 0.2 V) |
| `BATT_ARM_VOLT` | cells × (empty + 0.3 V) + 0.1 V × (cells − 1) |

- **Where the sources differ:** the curves are Mission Planner's, except that the thrust expo stops at 0.75, since the wiki warns against more without thrust-stand data (Mission Planner allows 0.80). Yaw acceleration follows Mission Planner (270 deg/s² at 10 in, the firmware default; the wiki says 200).
- **Left out:** `ACRO_YAW_P` (no longer exists), `ATC_RAT_YAW_FLTD` = 0 (outside its documented range, and without effect while yaw D is 0), and Mission Planner's optional failsafe, fence and T-Motor ESC sets.
- **P, I and D gains are never changed.**
- **Outside 5–30 in** the wiki gives no values, so the page calls the result an estimate. A value outside the metadata range is marked.
- **Nothing is written before the pilot has seen it.** Every value that would change is listed as old → new with a tick. Then *Write* sends the ticked ones one at a time, each verified as in ADR 0007.
- **Battery failsafe and arming voltages are listed but not ticked** *(maintainer)*: they decide when the vehicle lands by itself and whether it arms.
- **A drone that looks tuned gets a warning but may be written** *(maintainer)*. "Looks tuned" means that a rate gain is not at its default.
- **Disarmed only, one vehicle.** Arming, losing or switching the vehicle closes an unwritten review, and stops a running write before its next value. A value in it that someone else changes closes it too. After a failed write the review stays open with what is left. Other parameter fields are read-only while the review is open.
- **Afterwards** the page lists the next steps of the wiki's "Initial Tuning Flight". The app does none of them by itself.

### Lock Roll/Pitch
- **One edit writes both axes** *(maintainer)*. This changes "one edit, one write" of ADR 0007 for the roll and pitch pairs on this page only. The edited axis is written first, then the other one; both are verified.
- **Armed: one 1.5 s hold covers both.** The row names the second axis before the hold.
- The second write goes only to the same, live vehicle, and not to one that was armed in between without a hold. If it fails, a message says that roll and pitch may differ now, and the page lists the pair if they do.
- The lock starts on only when every roll and pitch pair on the vehicle is equal. While it is on, the page lists pairs that differ.

## Consequences
- Older firmware (4.6) works through its old names, shown with their 4.6 unit and range (most hold cm or centidegrees); the calculated acceleration limits are converted. That was checked with unit tests only, not with a 4.6 vehicle.
- Helicopters have no thrust curve, so they get the controller fields without the calculator. Planes and rovers get a message.
- The values are a starting point for a first hover, not a tune. They were not tried on a real drone.
- Changing the values or the write rules needs the maintainer's approval.

## References
- https://ardupilot.org/copter/docs/setting-up-for-tuning.html
- https://ardupilot.org/copter/docs/initial-tuning-flight.html
- https://ardupilot.org/copter/docs/tuning-process-instructions.html
- Mission Planner `GCSViews/ConfigurationView/ConfigInitialParams.cs`
