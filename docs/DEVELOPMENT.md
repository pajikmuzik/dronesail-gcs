# Development

How to run, test and debug the app. The rules for changes are in [Contributing](CONTRIBUTING.md); how the code is built up is in [Architecture](ARCHITECTURE.md). What you need to install is in the [README](../README.md#requirements).

## Run

```bash
npm run tauri dev
```

The first run compiles the Rust side (a few minutes); later runs are incremental.

`npm run dev` alone starts only the web UI on http://localhost:1420, with default settings and no native features. This is handy for quick UI work.

## SITL (simulated vehicles)

The scripts in `tools/sitl/` run ArduPilot's software-in-the-loop simulator from a native ArduPilot checkout next to this repository, in `../ardupilot-src` (override it with `ARDUPILOT_DIR`).

One-time setup:

```bash
git clone --recurse-submodules --shallow-submodules --depth 1 https://github.com/ArduPilot/ardupilot.git ../ardupilot-src
```

```bash
cd ../ardupilot-src && python3 -m venv .venv && .venv/bin/pip install empy==3.3.4 pymavlink MAVProxy pexpect future lxml dronecan
```

The scripts build the simulator on first use. **Xcode 16 or newer** needs a linker flag that the scripts set automatically: `LDFLAGS=-Wl,-no_fixup_chains`. Without it, linking fails with `pointer not aligned`. If you build by hand:

```bash
cd ../ardupilot-src && LDFLAGS="-Wl,-no_fixup_chains" .venv/bin/python ./waf configure --board sitl && .venv/bin/python ./waf copter
```

Start a vehicle:

```bash
tools/sitl/start-copter.sh
```

Also `tools/sitl/start-plane.sh` (add `--quadplane` for a QuadPlane) and `tools/sitl/start-rover.sh`. Each simulator serves:

- **TCP 127.0.0.1:5760**: the primary MAVLink port;
- **UDP to 127.0.0.1:14550**: a second link, for multi-link testing.

Options: `--wipe` resets parameters, `--with-mavproxy` adds a MAVProxy console (forwarding to UDP 14550/14551), and anything after `--` goes to `sim_vehicle.py`. The default location is ArduPilot's own, near Canberra; change it with `SITL_LOCATION=lat,lon,alt,heading`. Stop with Ctrl-C.

**From the app:** once a SITL binary is built (the first run of a start script builds it), Connect → SITL → **Start new** runs it without a terminal. The app looks for the ArduPilot checkout in the folder set in Settings → Connection and links, then `$ARDUPILOT_DIR`, then `~/ardupilot`, `~/ardupilot-src`, `~/src/ardupilot` (dev builds also try `../ardupilot-src` next to this repo). Each simulator gets the next free instance (TCP 5760, 5770, …) and its own folder in the app data dir; disconnecting its link or quitting the app stops it. To test the launcher against your build:

```bash
cargo test -p dronesail-gcs sitl_start_and_stop -- --ignored --nocapture
```

## Bench app (scripted tests)

`tools/bench/` builds a test copy of the app that scripts can drive against a simulator. Its guard blocks every write to a real drone. macOS only; see [tools/bench/README.md](../tools/bench/README.md).

It also takes the pictures of the user guide (`tools/bench/pictures.py`). They show the simulator only, never a real position. The simulator names your computer in its start messages, and some pages show folders and serial ports, so look at every picture before you commit it.

## Logs and settings

- Logs: `~/Library/Logs/io.github.pajikmuzik.dronesail/` (macOS), `%LOCALAPPDATA%\io.github.pajikmuzik.dronesail\logs\` (Windows), `~/.local/share/io.github.pajikmuzik.dronesail/logs/` (Linux). Set `RUST_LOG=debug` for more detail.
- Settings: `settings.json` in the app config directory (`~/Library/Application Support/io.github.pajikmuzik.dronesail/` on macOS). A corrupt file is kept as `settings.json.corrupt` and defaults are used.

## Installers

`npm run tauri build` makes the installers of the system it runs on, in `target/release/bundle/`. The ones for users come from GitHub (`.github/workflows/installers.yml`, [ADR 0032](adr/0032-installers.md)), which also installs and starts each of them. To try a build the same way:

```bash
python3 tools/installers/try_start.py --needs-map "target/release/bundle/macos/DroneSail GCS.app/Contents/MacOS/dronesail-gcs"
```

How a version is released: [RELEASING.md](RELEASING.md).
