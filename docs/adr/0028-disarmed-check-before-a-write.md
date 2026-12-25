# ADR 0028: Without the hold, a setting goes only to a vehicle that is disarmed right now

- **Status:** Accepted (2026-12-24, for M7.1). Amends ADR 0007 and ADR 0014.

## Context
An armed vehicle needs a 1.5 s hold for every write (ADR 0007). But the app learns only from the heartbeat, once a second, that the vehicle is armed. On the real drone a value was written 0.7 s after arming, without the hold. ArduPilot itself accepts `PARAM_SET` while armed, so the app is the only one that can prevent it.

## Decision
- **Every write says whether the pilot held the button.** With the hold it is sent at once, as before.
- **Without the hold the core checks first.** It keeps the message back, asks the autopilot for a `HEARTBEAT` with `MAV_CMD_REQUEST_MESSAGE`, and waits for the next heartbeat on that link:
  - disarmed: the message is sent;
  - armed: nothing is sent. The app says that the vehicle has just armed, and the value waits for a hold;
  - no heartbeat for 3.5 s: nothing is sent.
- **Every repeat is checked too.** If the vehicle armed after the first `PARAM_SET`, the app doesn't send it again. It only asks which value the vehicle has: the new one means written, any other one means that the value waits for a hold.
- The same goes for the lines of the OSD menu (`OSD_PARAM_CONFIG`). Reading is never held back.
- Pages that write several values at once (initial tune, motor mapping, RC channels) have no hold. They stop at the first value that is refused.

ArduPilot sends a requested heartbeat with its next messages (`GCS_MAVLINK::handle_command_request_message`, `libraries/GCS_MAVLink/GCS_Common.cpp`). If the request is lost or not known, the regular heartbeat decides, at most a second later.

## Consequences
- A write without the hold takes one more round trip: about 2 ms in the simulator, more over a radio.
- **A very small gap stays:** the time the heartbeat and the write need over the link. If the vehicle arms in just that moment, the write still arrives. Only the vehicle could close it.
- A heartbeat that was already on its way when the write was asked for counts as well, so over a slow radio the gap is as long as the radio's delay.
- Missions, fences and files still go by the state the app last heard. They are not part of this decision.
