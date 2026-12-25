#!/usr/bin/env bash
# Refreshes the parameter metadata bundled with the app (ADR 0007):
# ArduPilot's apm.pdef.xml for one stable release, gzipped, per vehicle.
#
#   tools/param-meta/update.sh 4.7.1
#
# Writes src-tauri/resources/param-meta/{copter,plane,rover,sub}.xml.gz and
# version.txt. Check the result with `cargo test -p dronesail-gcs param_meta`.
set -euo pipefail

version="${1:?usage: $0 <stable version, e.g. 4.7.1>}"
out="$(cd "$(dirname "$0")/../.." && pwd)/src-tauri/resources/param-meta"
base="https://autotest.ardupilot.org/Parameters/versioned"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# Fetch and check every file first, then replace the bundled set in one
# step: a failed fetch leaves the old set whole, never a mix of versions.
slugs=()
for pair in Copter:copter Plane:plane Rover:rover Sub:sub; do
  dir="${pair%%:*}"
  slug="${pair##*:}"
  url="$base/$dir/stable-$version/apm.pdef.xml"
  echo "fetching $url"
  curl --fail --silent --show-error --location --max-time 120 -o "$tmp/$slug.xml" "$url"
  grep -q "<paramfile>" "$tmp/$slug.xml" || { echo "not apm.pdef.xml: $url" >&2; exit 1; }
  gzip -9 -n -c "$tmp/$slug.xml" > "$tmp/$slug.xml.gz"
  slugs+=("$slug")
done
printf '%s\n' "$version" > "$tmp/version.txt"

mkdir -p "$out"
for slug in "${slugs[@]}"; do
  mv "$tmp/$slug.xml.gz" "$out/$slug.xml.gz"
done
mv "$tmp/version.txt" "$out/version.txt"
ls -l "$out"
