#!/usr/bin/env bash
# Builds "DroneSail Bench", a test copy of the app that scripts can drive (macOS only).
# Same code as the app; build output, token and app go to tools/bench/.run (gitignored).
set -euo pipefail
REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BENCH="$REPO_DIR/tools/bench"
RUN="$BENCH/.run"
APP="DroneSail Bench"

[[ "$(uname)" == "Darwin" ]] || { echo "error: the bench app is built on macOS only" >&2; exit 1; }
mkdir -p "$RUN"
cd "$REPO_DIR"

echo "Building the frontend…"
npx vite build --outDir "$RUN/dist" --emptyOutDir >"$RUN/vite.log" 2>&1 || { tail -30 "$RUN/vite.log" >&2; exit 1; }
python3 "$BENCH/patch.py" "$RUN"

echo "Building the app…"
npx tauri build --debug --bundles app --config "$RUN/tauri.conf.json" >"$RUN/tauri.log" 2>&1 ||
  { tail -30 "$RUN/tauri.log" >&2; exit 1; }
TARGET="${CARGO_TARGET_DIR:-$REPO_DIR/target}"
rm -rf "${RUN:?}/${APP:?}.app"
mv "$TARGET/debug/bundle/macos/$APP.app" "$RUN/"
echo "Ready: $RUN/$APP.app"
