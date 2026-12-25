# Joystick (design only)

- **Status:** design, not built. No milestone yet. Flying by joystick is safety behaviour: every rule under "Safety rules" needs the maintainer's approval before any code.
- ArduPilot facts are from the source at `d0846bf` (master, December 2026).

## Goal
Fly a vehicle with a gamepad or USB joystick from the ground station, as a second way to steer. It does not replace an RC transmitter.

## What ArduPilot does

| Fact | Source |
|---|---|
| `MANUAL_CONTROL` sets RC overrides for four channels: `y` roll, `x` pitch, `z` throttle, `r` yaw. The values are scaled between each channel's `RCn_MIN` and `RCn_MAX` | `GCS_Common.cpp` `manual_override` |
| It is accepted only from the ground station's own system ID (`MAV_GCS_SYSID`, up to `MAV_GCS_SYSID_HI`; older firmware `SYSID_MYGCS`) and only if `target` is the vehicle | `handle_manual_control`, `GCS::sysid_is_gcs` |
| Copter and Plane: `z` is 0 to 1000. Copter ignores the whole message if `z` is negative | `GCS_MAVLink_Copter.cpp`, `GCS_MAVLink_Plane.cpp` `handle_manual_control_axes` |
| Rover: `y` steers and `z` is the throttle, −1000 to 1000. The other two axes are not used | `GCS_MAVLink_Rover.cpp` |
| An axis with `INT16_MAX` is given back to the radio | `manual_override` |
| Buttons do nothing on Copter, Plane and Rover. Only ArduSub uses them | the same functions |
| An override ends `RC_OVERRIDE_TIME` after the last message (default 3 s, 0 forbids overrides, −1 never ends them) | `RC_Channel::has_override` |
| Overrides are refused with `RC_OPTIONS` bit 1, or while a switch with function 46 (RC Override Enable) is off. With bit 14, moving a stick on the transmitter ends them | `RC_Channel::set_override`, `RC_Channels::read_input` |
| Each message counts as a sign of life of the ground station, like a heartbeat | `sysid_mygcs_seen` |
| New overrides count as RC input, so the radio failsafe does not start while they arrive | `RC_Channels::read_input`, `Copter::read_radio` |
| Arming with the rudder stick works with overrides too: yaw held right at zero throttle can arm | `rudder_arm_disarm_check` in `read_input` |

## Design
1. **Reading the device:** in Rust, not in the page. A web page only sees a gamepad after a button press, and its timers slow down when the window is hidden. The candidate is the `gilrs` crate (MIT/Apache-2.0); a new dependency, so ask first.
2. **State machine** in `gcs-core`, with a fake clock in its tests: `Off → Ready → Active → Released`. It turns axis values into `MANUAL_CONTROL` at a fixed 20 Hz while active and sends nothing otherwise.
3. **Mapping** per device: axis, direction, dead zone (5 % at first) and expo. Saved in the settings. Live bars show the result before anything is sent.
4. **Buttons** can run the app's own actions (mode change, take-off, loiter), through the same confirmations as on the screen. E-stop and force-arm cannot be put on a button.
5. **Setup** is a page in Settings › Tools. In the Live view a pill says "Joystick active", with a button that releases it.

## Safety rules (to approve first)
- Off at every start of the app. Turning it on is a deliberate act on one vehicle and is never remembered.
- It cannot be turned on while the vehicle's `RC_OVERRIDE_TIME` is −1, because then losing the link would leave the last stick positions in force. If it is 0, the app says that the vehicle refuses overrides.
- It starts only with the sticks in the middle and the throttle where the vehicle's current throttle is, or in a mode in which the middle means "hold".
- Unplugging the device, a device without new values, a hidden or frozen app, or the Release button: send `INT16_MAX` on all axes a few times, then stop. The transmitter takes over at once, not after 3 s.
- A vehicle without a working transmitter: say plainly that losing this link starts the failsafe, and which one is set.
- Never send yaw right together with zero throttle to a disarmed vehicle, so the sticks cannot arm it. Arming stays with the button and its confirmation.
- Two ground stations: both would write the same channels. Warn if `RC_CHANNELS` moves against the sent values.

## Tests
State machine with a fake clock; loss of the device; a stopped driver; the scaling against each vehicle type; SITL: steer in Loiter, pull the link, measure how long the override lasts.

## Open questions
- Is a joystick wanted at all for real flights, or only for the simulator? For the simulator most of the rules above could be simpler.
- Rate 20 Hz on a slow telemetry radio: `MANUAL_CONTROL` needs about 30 bytes each time, so about 600 bytes a second.
