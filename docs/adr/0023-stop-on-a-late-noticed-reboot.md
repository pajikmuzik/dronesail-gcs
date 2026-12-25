# ADR 0023: A motor stop when a reboot is noticed late

- **Status:** Accepted (2026-12-23, for M7.1). Amends ADR 0010.

## Context
ADR 0010 ends a held motor test without a stop when the vehicle reboots, because a reboot ends the test. But the app learns of a reboot from the vehicle's clock (`SYSTEM_TIME`) going back, and behind a radio that can come long after the reboot. A test started in between runs on the vehicle that has already rebooted. The app then forgot the test, the motor ran on until the vehicle's own 1.5 s were over, and Stop, Disarm and the E-stop sent nothing that ends a test. In SITL the motor ran on for 1.2 s.

## Decision
- **When a reboot is noticed while a test is held, the core sends one motor test stop** and ends the hold. The page puts its sliders to 0, as after any ended hold.
- **The guard against a keep-alive that starts the motor again stays** when a reboot is noticed. It lapses by itself after 2 s.
- Without a held test nothing is sent.

## Consequences
- A test that is still held when the reboot is noticed began after it: a vehicle that restarts is silent for longer than the 1.5 s after which a hold ends anyway. So the stop normally reaches a running test; the start may have been lost while the vehicle restarted.
- If it ever reached a vehicle without a running test, it would start one with no time: the vehicle arms its motors and disarms them again without giving the motor any throttle, and says "starting motor test" and "finished motor test".
- The stop is sent once, like every stop. If it is lost, the 1.5 s timeout ends the test, as in ADR 0010.
- The app doesn't ask for lost telemetry again while a test is held, so a reboot is rarely noticed during one.

## References
- `ArduCopter/motor_test.cpp`: `mavlink_motor_test_start`, `motor_test_output`, `motor_test_stop`
- `sitl_reboot_noticed_during_a_motor_test`
