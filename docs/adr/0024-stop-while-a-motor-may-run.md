# ADR 0024: Stop works for as long as a motor may run

- **Status:** Accepted (2026-12-23, for M7.1). Amends ADR 0010, extends ADR 0023.

## Context
A held motor test ends in the app before it ends on the vehicle when the vehicle goes unheard for 1.5 s, or when its answers to the start or its first heartbeats are lost. The vehicle may still hear the app, so the motor runs on until the 1.5 s of the last command are over. In that time Stop, Disarm and the E-stop sent no motor test stop, and a disarm alone does nothing during a motor test. In SITL the motor ran on for 1.5 s after Stop.

With two links to one vehicle, a stop could also go to the link that had just failed, or overtake a keep-alive on a slower link, which then started the motor again.

## Decision
- **For 2 s after the last motor test command, Stop, Disarm and the E-stop always send the motor test stop**, whether or not the app still holds the test: 1.5 s for the test and 0.5 s for the way there.
- **Every press sends it again**, because a stop can be lost too. The Stop button stays on while the page says "Stopping…". Closing the page, hiding the app, or another vehicle becoming active in that time sends it again too.
- **A stop goes out once on every open link** to the vehicle. Each link keeps its order, so the stop comes after any keep-alive on it. Keep-alives still use one link.
- **Motor test commands, Disarm and the E-stop skip links that have failed**, also while those still count as recently heard. A test still doesn't start when the vehicle was heard last in a replayed log, because its armed state would be the log's.
- Other actions stop a held test as before, and send nothing without one.

## Consequences
- In SITL, with nothing heard from the vehicle, all three stop the motor within 0.3 s.
- A stop may reach a vehicle whose test is already over. It then starts one with no time: the motors arm, get no throttle and disarm (ADR 0023).
- If somebody really armed the vehicle on the ground within those 2 s, the stop cuts its motors, which is what was asked for. `motor_test_stop` doesn't clear `AP_Arming`'s own armed state, so the vehicle may then refuse to arm until it is restarted. In the air the vehicle refuses the motor test, and only the disarm counts.
- If nothing reaches the vehicle, the 1.5 s timeout ends the test, as in ADR 0010.

## References
- `ArduCopter/motor_test.cpp`: `mavlink_motor_control_check`, `mavlink_motor_test_start`, `motor_test_output`, `motor_test_stop`
- `ArduCopter/AP_Arming_Copter.cpp`: `disarm`
- `sitl_stop_while_the_vehicle_is_unheard`
