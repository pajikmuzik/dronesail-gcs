# Bench app

**DroneSail Bench** is a test copy of the app that scripts can drive: they press the real pages' buttons and read what the pages show. It is used to rehearse a round of `docs/DRONE_TESTING.md` in the simulator, and to do the steps on the drone that only read.

It is the same code as the app, with three differences:

- every call from the pages to the Rust core goes through a **guard** (`guard.js`);
- a **driver** (`driver.js`) takes commands from a script on this computer;
- its own name and identifier, so its settings and recordings stay apart from the real app's. (Saved vehicle logs and `.tlog` files go to the same folder as the app's.)

macOS only, Python 3 without extra packages.

## Use

Build it, and again after every change to the app or to the guard:

```bash
tools/bench/build.sh
```

Then run a script. The app window opens and closes by itself; the exit code is 1 if a check fails. **One script at a time**, because there is one test copy.

| Script | What it does | Vehicle |
|---|---|---|
| `sim_pages.py` | every step opens, confirmations (G.1, G.5, G.7) | starts its own simulator |
| `sim_writes.py` | a reviewed write, a cut write, a reboot (G.8, G.9, G.11) | starts its own simulator |
| `sim_radio.py` | switches, writing while armed, the stop switch, a lost radio (G.12, G.13, G.16 to G.18) | starts its own simulator |
| `sim_start.py` | the first start: safety notice, then the guide; both leave when the vehicle arms; opens the log folder in Finder | starts its own simulator |
| `sim_arming.py [FOLDER]` | the arming checks on Sensors → Health: ticks, Write, all off, all on, the dots, armed (G.21) | starts its own simulator |
| `sim_front.py` | a motor test stops when the app is minimised or another app is in front, and stays off (ADR 0033); shows Finder for a moment | starts its own simulator |
| `sim_restart.py radio`, `sim_restart.py cable` | what the guide claims after a silence and after a restart (G.6) | starts its own simulator |
| `pictures.py [NAME …]` | takes the pictures in `docs/user/images`; needs `cwebp`. Look at each one before you commit it | starts its own simulator |
| `drone_read.py PORT [SAVED.param]` | every step at three window sizes; compares the parameters with a saved file | a real drone over USB, reading only |

The simulator is the binary that `tools/sitl/start-copter.sh` builds, from `../ardupilot-src` or `ARDUPILOT_DIR`.

By hand: `tools/bench/bench.py run` starts the test copy, and in another terminal:

```bash
tools/bench/bench.py '{"op": "go", "hash": "#/live"}' '{"op": "text"}'
```

## The guard

- **Reading is a list.** A command that isn't on it is blocked, so a new command stays blocked until somebody adds it.
- **Writing goes only to a simulator on this computer.** `params_set`, `vehicle_action` (arm, reboot, modes, calibration, motor test) and `mission_upload` pass only with exactly one link, TCP to `127.0.0.1`, and only if no serial port was opened since the app started.
- **Never, not even to a simulator:** flashing, the app's own emergency stop, the forced arm, files on the drone.
- `build.sh` stops if it doesn't find exactly the one call to the core that it replaces.
- `guard.spec.js` tests these rules; it runs with `npm run test`.

What it doesn't do:

- **It can't tell a simulator from a forwarder.** A program on this computer that passes TCP on to a real drone (MAVProxy, for example) looks like a simulator. Don't run one next to the bench app.
- "Read-only" is about settings and commands. Like the app, the test copy still sends its heartbeat and asks for the messages it needs.
- `size` and `minimize` in the driver go past the guard; they only change the test copy's own window.

### Writing to the real drone

Not possible as committed, on purpose. A step that writes, arms or reboots needs a go from the person responsible for the drone (see `docs/DRONE_TESTING.md`). The guard can be changed locally, for one run, to let exactly the agreed values through over the only link, USB, while disarmed. If you need that:

1. name the exact values, and get the go for them;
2. rehearse the same script in the simulator;
3. put the old values back, also when the script fails, and compare all parameters with the saved file;
4. undo the change and build again. **Never commit it.**

## How it works

`server.py` listens on `127.0.0.1:47821` and hands commands from the script to the test copy, one at a time. Every request needs a random token that `build.sh` makes in `.run/token`. The driver knows a fixed list of operations and runs no code from outside. `patch.py` puts the guard and the driver into the built pages; `bench.py` holds the helpers for scripts, `sim.py` starts the simulator.

Everything that is built or recorded goes to `tools/bench/.run/`, which git ignores. **Don't give the built app to anybody:** the token is in it.
