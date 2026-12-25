#!/usr/bin/env bash
# Shared launcher for ArduPilot SITL. Sourced by start-copter.sh, start-plane.sh
# and start-rover.sh; not meant to be run directly.
#
# What you get (no MAVProxy by default, so the GCS is the only client):
#   TCP  127.0.0.1:5760   SERIAL0, the primary MAVLink port (connect here)
#   UDP  127.0.0.1:14550  SERIAL1 streamed to a UDP listener (a second link)
#
# Environment:
#   ARDUPILOT_DIR   ArduPilot checkout (default: ../ardupilot-src next to this repo)
#   SITL_LOCATION   lat,lon,alt_msl_m,heading_deg (default: ArduPilot's own, near Canberra)
#   SITL_SPEEDUP    simulation speed factor (default: 1)
#   SITL_RITW_TERMINAL  how sim_vehicle.py starts the simulator (default: inline
#                   in this terminal; e.g. "screen -D -m" or unset + tmux)
#
# Flags:
#   --with-mavproxy   also start MAVProxy (console) and forward to UDP 14550/14551
#   --wipe            wipe EEPROM and reload default parameters
#   --                pass everything after it to sim_vehicle.py
set -euo pipefail
# Note: written for macOS's bash 3.2 too (empty arrays need the ${a[@]+...} form).

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ARDUPILOT_DIR="${ARDUPILOT_DIR:-$(cd "$REPO_DIR/.." && pwd)/ardupilot-src}"
SITL_LOCATION="${SITL_LOCATION:--35.363261,149.165230,584,353}"
SITL_SPEEDUP="${SITL_SPEEDUP:-1}"
# sim_vehicle.py otherwise opens a new Terminal.app window via osascript on
# macOS (hangs without Automation permission) or an xterm on Linux. "env" runs
# the simulator inline, so its output appears here and Ctrl-C stops everything.
export SITL_RITW_TERMINAL="${SITL_RITW_TERMINAL-env}"

die() {
  echo "error: $*" >&2
  exit 1
}

# run_sitl <vehicle> <waf target> <binary> <frame> [script args...]
run_sitl() {
  local vehicle="$1" target="$2" binary="$3" frame="$4"
  shift 4

  local with_mavproxy=0 wipe=0
  local passthrough=()
  while (($#)); do
    case "$1" in
      --with-mavproxy) with_mavproxy=1 ;;
      --wipe) wipe=1 ;;
      --) shift; passthrough=("$@"); break ;;
      *) die "unknown option: $1 (use -- to pass options to sim_vehicle.py)" ;;
    esac
    shift
  done

  [[ -d "$ARDUPILOT_DIR/Tools/autotest" ]] ||
    die "ArduPilot not found in $ARDUPILOT_DIR. Set ARDUPILOT_DIR or see docs/DEVELOPMENT.md (SITL)."
  local python="$ARDUPILOT_DIR/.venv/bin/python"
  [[ -x "$python" ]] || die "Python venv missing: $ARDUPILOT_DIR/.venv (see docs/DEVELOPMENT.md, SITL)."

  if [[ ! -x "$ARDUPILOT_DIR/build/sitl/bin/$binary" ]]; then
    echo "Building $binary for SITL (first run only)…"
    (
      cd "$ARDUPILOT_DIR"
      # Xcode 16+ linker rejects ArduPilot's packed pointer data with chained
      # fixups ("pointer not aligned"); disabling chained fixups works around it.
      if [[ "$(uname)" == "Darwin" ]]; then export LDFLAGS="-Wl,-no_fixup_chains"; fi
      "$python" ./waf configure --board sitl
      "$python" ./waf "$target"
    )
  fi

  # Each vehicle keeps its EEPROM and logs in its own folder (gitignored).
  local run_dir="$REPO_DIR/tools/sitl/.run/$vehicle"
  mkdir -p "$run_dir"
  cd "$run_dir"

  local args=(
    -v "$vehicle" -f "$frame"
    --no-rebuild
    --custom-location "$SITL_LOCATION"
    --speedup "$SITL_SPEEDUP"
  )
  ((wipe)) && args+=(--wipe-eeprom)
  if ((with_mavproxy)); then
    # MAVProxy owns SERIAL0 and forwards it to UDP listeners.
    args+=(--console --out udp:127.0.0.1:14550 --out udp:127.0.0.1:14551)
  else
    args+=(--no-mavproxy -A "--serial1=udpclient:127.0.0.1:14550")
  fi

  echo "SITL $vehicle ($frame) at $SITL_LOCATION"
  if ((with_mavproxy)); then
    echo "  MAVProxy console; UDP out 127.0.0.1:14550 and :14551"
  else
    echo "  TCP 127.0.0.1:5760 (primary), UDP out 127.0.0.1:14550"
  fi
  exec "$python" "$ARDUPILOT_DIR/Tools/autotest/sim_vehicle.py" "${args[@]}" ${passthrough[@]+"${passthrough[@]}"}
}
