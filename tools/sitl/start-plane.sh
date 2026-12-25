#!/usr/bin/env bash
# ArduPlane SITL. Add --quadplane for a QuadPlane. Other options: tools/sitl/common.sh.
source "$(dirname "$0")/common.sh"
frame=plane
if [[ "${1:-}" == "--quadplane" ]]; then
  frame=quadplane
  shift
fi
run_sitl ArduPlane plane arduplane "$frame" "$@"
