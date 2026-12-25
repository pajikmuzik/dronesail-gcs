# ADR 0021: Upload corrections for ArduPilot

- **Status:** Accepted (2026-12-23, for M7.1). Amends ADR 0006. The refusal of blank params was added after the review of the third fix.

## Context
The tests with the real drone and the simulator found three faults in mission and fence uploads:
- After every fence write the app reported "4 sent, 0 read back", though the drone had stored the fence. ArduPilot accepts a fence, sets its count to 0 and counts the points in its next fence update.
- A mission of only home, written to a vehicle without a mission, left a stray waypoint at home. ArduPilot first stores its own home and then appends the item it gets.
- A `.plan` file with an unset param was refused as a whole. The app sent MAVLink's NaN, which ArduPilot takes only in a few params.

## Decision
- **Fence count:** when the count read back after a fence upload doesn't match, the app asks again after 400 ms, up to 5 times. Only then is it an error. Missions and rally points are not asked for again.
- **Only home:** a mission of only the home item is sent as `MISSION_CLEAR_ALL`, like an empty list. Reading back nothing, or only the vehicle's own home, is a match.
- **Unset params:**
  - a param ArduPilot ignores is sent as 0;
  - a param it acts on must have a value. Otherwise the app refuses the upload before sending anything and names the item and the param.

## Consequences
- A fence that really is missing is reported about 2 s later than before.
- An empty or home-only mission can't be written while the vehicle is armed and flying its mission: `AP_Mission::clear` refuses it, and the app says why. Before, a home-only list was accepted and cut the running mission short.
- 0 would be a command of its own in some params: a blank delay would hold a Copter until midnight UTC. That is why unset is not simply 0 everywhere.
- The list of params in use (`missions::used_params`) follows ArduPilot d0846bf. A command that isn't listed counts as using all four, so a gap leads to a refusal, not to a wrong value.

## References
- `AC_PolyFence_loader::write_fence`, `index_eeprom`
- `AP_Mission::add_cmd`, `clear`, `sanity_check_params`, `mavlink_int_to_mission_cmd`
- `ModeAuto::do_nav_delay`
