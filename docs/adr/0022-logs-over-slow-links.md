# ADR 0022: Logs over slow links

- **Status:** Accepted (2026-12-23, for M7.1). Amends the download part of ADR 0015.

## Context
ADR 0015 asks for a whole log in one go. With the real drone over ELRS that drowned the telemetry:
- ArduPilot sends a log as fast as its serial port allows. It doesn't look at how full the radio is (`AP_Logger_MAVLinkLogTransfer.cpp`). The port carried 46 kB/s, the radio about 2 kB/s, and the receiver has room for 1 kB. Most of the log was lost, and live values were 12.5 s old.
- The request to stop was sent once. The drone sent the log to its end all the same.

Small requests have a danger of their own. After each one ArduPilot closes the log. If it also logs while disarmed (`LOG_DISARMED` not 0), it may start a new log in the pause. In the simulator that made 10 new logs in 10 seconds.

## Decision
- **Small parts first.** A download starts with 360 bytes and waits for them. While parts come fast, the next one is twice as large; from 1440 bytes on, the app asks for the whole log in one request, as before. On a slow link a part stays at 540 bytes or less. A lost part halves the next one.
- **Speed is how fast the packets follow each other**, not how long the first one takes. A distant internet link or a slow memory card isn't a slow radio.
- **On a slow link the app first asks for `LOG_DISARMED`.** If it is not 0, the download ends and says why. The app doesn't change the setting itself.
- **A cancelled log is stopped again**, once a second and at most 15 times, while its data keeps coming. After 5 quiet seconds the app leaves it alone, because another ground station may be reading it.

## Consequences
- Live values stay fresh during a download. Through a simulated ELRS link (1950 bytes/s, 1 kB of room), telemetry waited 0.47 s at most and the log was identical.
- That link carried 1.25 kB/s of log: about 14 minutes for each MB. The real ELRS link carried 1.15 kB/s, or 15 minutes for each MB, and no value was more than 2.3 s old.
- USB is as fast as before: 3.6 MB from the simulator in 1.3 s.
- A radio that loses many packets is slower still. USB stays the advice for logs.

## References
- ArduPilot `libraries/AP_Logger/AP_Logger_MAVLinkLogTransfer.cpp`, `AP_Logger_File.cpp` (`periodic_1Hz`)
- https://mavlink.io/en/messages/common.html#LOG_REQUEST_DATA
