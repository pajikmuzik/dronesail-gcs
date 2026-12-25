#!/usr/bin/env bash
# Rover SITL (skid-steer rover). Options: see tools/sitl/common.sh.
source "$(dirname "$0")/common.sh"
run_sitl Rover rover ardurover rover "$@"
