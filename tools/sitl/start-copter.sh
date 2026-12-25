#!/usr/bin/env bash
# ArduCopter SITL (quad X). Options: see tools/sitl/common.sh.
source "$(dirname "$0")/common.sh"
run_sitl ArduCopter copter arducopter quad "$@"
