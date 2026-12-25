# ADR 0009 — Motor test

- **Status:** Accepted (2026-12-21, maintainer's answers for M4.R4). Checked against ArduPilot master `ArduCopter/motor_test.cpp`, `GCS_MAVLink_Copter.cpp`, `libraries/AP_Motors/AP_MotorsMatrix.cpp`, and in SITL (`sitl_motor_test`).

## Context
Flight Controller › Motors needs a motor test to check each motor's position and spin direction. ArduPilot does it with `MAV_CMD_DO_MOTOR_TEST` (`Copter::mavlink_motor_test_start`):
- `param1` test-order number (1 = motor A, the front-right one, then clockwise), `param2` throttle type (0 = percent of `MOT_PWM_MIN`…`MOT_PWM_MAX`), `param3` throttle, `param4` time in s (clamped to 600 s), `param5` how many motors in sequence. In a sequence each motor spins for the time, idles for half of it, then the next one starts.
- The vehicle refuses unless landed, its safety switch is off, RC is calibrated (for percent throttle) and the motors are not emergency-stopped (STATUSTEXT "Motor Test: …").
- For the test it **arms the motors itself, turns off the radio (throttle) and GCS failsafes and sets the EKF failsafe to report-only**. No heartbeat check stops it: if the link drops, only its time ends it.
- A second command while a test runs replaces it (start time, motor, count, time). Time 0 with count 1 therefore stops the whole test at the vehicle's next update (≈ 0.25 s in SITL).
- **It does not refuse a test while armed on the ground** (it checks "landed" only; seen in SITL). At the end it disarms.
- There is no other stop command; throttle 0 still outputs `MOT_PWM_MIN`.

## Decision
- **Copter only, disarmed only.** The core refuses a test (`ActionUnavailable::Armed`) while the vehicle reports armed, while this GCS's arm command is unanswered, and for 3 s after it was accepted, because the armed flag arrives only with the next heartbeat (1 Hz). This is the only armed check: the vehicle would accept it. Arming by RC or another GCS shows only with that next heartbeat (up to 1 s).
- **Limits (maintainer):** throttle 0–100 % with a warning above 20 %; time 1–10 s per motor. The core refuses anything outside (`OutOfRange`), and the page offers only what the core accepts. The 10 s cap bounds what one test can do with the failsafes off and the link down.
- **Press once, Stop button (maintainer):** a press runs one motor (or all in order) for the set time. Stop and leaving the page send the stop (time 0, count 1).
- **A stop is sent only while a test this GCS sent may still run** (its planned length plus 3 s) **and the vehicle shows armed** (or the test went out less than 1.5 s ago, before a heartbeat can show it). Otherwise "stop" would start a new zero-length test that disarms the vehicle at its end; the core sends nothing and reports done. A refused start counts as not running; an unanswered one may have started, so Stop stays available. Only an accepted stop ends the window, so a lost or refused stop can be sent again. A vehicle reboot clears it.
- **Stop works while a start is on its way:** the page sends the stop as soon as the start is accepted, and does the same if the page closed meanwhile.
- **One test at a time:** a start while the previous one may still run is refused (`MotorTestRunning`).
- **Unlock (maintainer):** an "Enable motor test" switch and a "The propellers are removed" tick, both needed, under a warning that says what the vehicle does to its failsafes. Both reset when the page closes, the link drops, the active vehicle changes or the vehicle arms (other than by its own test).
- The frame picture, test letters and spin directions come from ArduPilot's motor tables (quad +, X, V, H; hexa and octa +, X; octaquad +, X; Y6). Other frames get the test letters without a picture.

## Consequences
- Link loss during a test leaves a motor spinning for at most the remaining time (≤ 10 s, or the sequence length for "All in order": 4 motors at 10 s = 55 s). The page says so; the warning says so before the test.
- QuadPlane and Rover motor tests (different parameters) are not offered yet.
- Changing the limits or the unlock needs the maintainer's approval (a safety-affecting change).
