# ADR 0010 — Motor test: held sliders with a keep-alive

- **Status:** Accepted (2026-12-22; ALL changed to "together" the same day). Replaces the run style of [ADR 0009](0009-motor-test.md) (press once, up to 10 s). Its unlock, armed guard and throttle limits stay. Checked against ArduPilot master `ArduCopter/motor_test.cpp`, `motors.cpp`, `AP_Motors_Class.cpp` and in SITL (`sitl_motor_hold`).

## Context
Pilots know Betaflight-style sliders: raise M2 and motor 2 spins at that throttle until the slider is back at 0. A slider stays where it is let go, with no time limit. What ArduPilot gives:
- A test addresses one motor at a time (one `motor_test_seq`) and **writes only that motor**: `AP_MotorsMatrix::_output_test_seq` leaves every other output as it was until the test ends. Moving straight from motor A to motor B leaves A spinning (seen in SITL). So several motors spin together when each is sent once; the plan first said this is impossible (§9 #10).
- `MAV_CMD_DO_MOTOR_TEST` while a test runs only replaces the motor, throttle and timeout and restarts the clock. It repeats no checks. So a short timeout sent again and again keeps a motor spinning, and it stops by itself when the messages stop.
- **The same command starts a new test when none is running.** The vehicle ends a test itself when its time is up (a link outage) or the motors are interlocked (RC motor emergency stop or interlock switch: "Motor Test: cancelled", "finished motor test"). A keep-alive that carried on blindly would start the motor again.
- **A disarm does nothing during a motor test.** The test arms only the motors (`motors->armed(true)`), not `AP_Arming`, so `AP_Arming::is_armed()` is false: `MAV_CMD_COMPONENT_ARM_DISARM`, forced or not, is answered "accepted" and ignored, and the RC arm switch is ignored too (`AP_Arming::disarm` returns early). Seen in SITL with a second GCS.
- The failsafes are off during the test (ADR 0009), so nothing on the vehicle but the timeout stops it when the link drops.

## Decision
- **Three requests:** `MotorTestHold` starts (all guards of ADR 0009), `MotorTestUpdate` renews and may change motor or throttle, `MotorTestStop` ends it. **An update never starts a test:** without a running hold it is refused (`MotorTestEnded`) and the page puts its sliders to 0.
- **The core keeps it alive:** every 0.5 s with a 1.5 s timeout, and at once (at most every 0.1 s) when the motor or throttle changes. The page must renew the hold within 1 s; it does so every 0.3 s. If it does not (page closed, app frozen), the core sends the stop.
- **The core tracks what every motor of the hold was last sent.** Motors that must stop are sent to 0 % (`MOT_PWM_MIN`) before anything else, then lowered ones, then the rest, longest waiting first. Every change is sent twice, and every 0.5 s one motor's value is repeated in rotation, even while a slider keeps moving. So a motor whose 0 % message was lost is sent it again: on a quad within 1 s if one was lost, 2.5 s if both were.
- **The hold ends without a stop command, and is never resent,** when
  - the vehicle says "finished motor test", or refuses a command;
  - nothing is heard from it for 1.5 s: its test may have timed out unseen;
  - a heartbeat shows it disarmed after having shown it armed, or never shows it armed within 3 s;
  - no link to the vehicle is left, or it reboots.
- **Any other action of this GCS stops the hold first:** the core sends the motor test stop, then the action. For Disarm and the E-stop, the stop is what stops the motor.
- **If a keep-alive started the test again after the vehicle had ended it,** the core ends the hold and sends one stop. It sees this from "starting motor test" within 2 s of an ended hold, or more than 1 s into a running one (the end itself went unheard).
- **Start and stop are sent once, never retried.** A start retried after the slider went down would spin the motor again; a stop retried after the test ended would start a zero-length test, which disarms. A lost start is covered by the next keep-alive, a lost stop by the 1.5 s timeout.
- **ALL spins every motor together** at its throttle (2026-12-22, once SITL had shown that it is possible). Each motor needs its own command, 0.1 s apart, so four motors come up, change or follow the slider within about 0.7 s, twelve within about 1.5 s. A stop needs only one command and stops them all at once.
- **The page** also stops when the app is hidden (since [ADR 0033](0033-motors-stop-when-not-in-front.md) the core stops whenever the window isn't in front), the test is locked, the link drops or the active vehicle changes. Raising one slider puts the other to 0. A slider moves only by its thumb or by keys (arrows 1 %, Page Up/Down 10 %, Home 0): a tap on the track does not jump to that throttle, and End is off. Stop puts everything to 0, and so does Esc while a slider has the focus; elsewhere Esc closes Settings, which stops the motor too.
- Throttle 0–100 % with the warning above 20 %, as in ADR 0009.

## Consequences
- A motor stops within 1.5 s of the last keep-alive that arrives; with a frozen page within about 1 s plus the vehicle's reaction. This replaces ADR 0009's worst case of 55 s.
- **The RC arm switch and other ground stations cannot stop the motor by disarming.** The page says so. From outside, the RC motor emergency stop (`RCn_OPTION` 31), the safety switch or the battery stop it; ArduPilot also refuses to start a test with the first two active, which ends the hold.
- When the vehicle ends a test, one keep-alive (due within 0.5 s) may start it again until the core's stop arrives, at most 1.5 s if that is lost. If "finished motor test" and "starting motor test" are both lost and no heartbeat falls into the gap, the motor runs on until the slider goes down.
- After a stop the vehicle still reports itself armed until its next heartbeat (up to 1 s); the sliders stay off until then.
- While a hold runs, a pilot arming by RC cannot be told from the test's own arming; the vehicle disarms when the test ends.
