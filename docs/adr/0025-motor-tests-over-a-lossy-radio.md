# ADR 0025: Motor tests over a lossy radio

- **Status:** Accepted (2026-12-23, for M7.1). Amends ADR 0010.

## Context
Two faults of the first motor round over ELRS:

- **A held motor stopped by itself after 27 s.** Two keep-alives in a row were lost. At one every 0.5 s, with a 1.5 s timeout, the third then came at the moment the test ended, and started the motor again for 0.2 s.
- **A second vehicle appeared and took over the Motors page.** One damaged message had a valid checksum, most likely by chance, and read as a heartbeat of system 0 with a generic autopilot. The page used the vehicle with the lowest ID.

System ID 0 means "every system" as a target. No system has it as its own ID (<https://mavlink.io/en/guide/routing.html>).

## Decision
- **The keep-alive is sent every 0.25 s**, not every 0.5 s. The core's clock ticks every 0.1 s, so in practice it is every 0.3 s. Three lost in a row no longer stop a motor. **The 1.5 s timeout stays**, so a broken link stops the motor as fast as before.
- **The repeat in rotation first takes a motor whose 0 % was sent only once.** Otherwise the faster rhythm would start the next motor before that. A lowered motor may wait 0.1 s longer for it.
- **A message from system 0 is dropped.** It makes no vehicle, keeps no link alive and isn't forwarded. It stays in the `.tlog`, in the MAVLink inspector and in the app's log file.
- **The vehicle in use stays in use until its link is closed**, also while it is silent. A vehicle that turns up later never replaces it. Before, the lowest ID always won.

## Consequences
- One motor command takes about 44 bytes, so the keep-alive needs about 150 B/s up instead of 90. ELRS carries about 300 B/s up at 250 Hz and 735 at 333 Hz.
- Four lost in a row still stop the motor. The next keep-alive may still start it again for a moment, until the app's stop arrives, as in ADR 0010. That is less likely now, not impossible.
- Damaged data can also pass as a message of another ID. It then still adds a vehicle, but can't take over the page from one in use. Only if it comes before the real vehicle's first heartbeat does the page show the false one; closing and opening the link clears that.
- With two real vehicles, the one heard first is shown. To see the other one, close the link of the first, until the app has a selector. The same goes for a vehicle whose system ID was changed: the old ID stays on the page until the link is closed.

## References
- `ArduCopter/motor_test.cpp`: `motor_test_output`, `mavlink_motor_test_start`
- `sitl_motor_hold_over_a_bad_radio`, which uses the recorded message; `a_heartbeat_from_system_0_is_no_vehicle_and_leaves_a_motor_hold_alone`
