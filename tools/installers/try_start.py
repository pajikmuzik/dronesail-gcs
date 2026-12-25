#!/usr/bin/env python3
"""Starts an installed app and waits until its page and map are on screen.

    try_start.py [--shot picture.png] [--needs-map] program [arguments]

The app logs "start finished" when the page is shown (`start_time.rs`), so this
finds a missing library, a web view that doesn't load and a crash at the start.
It runs with a home folder of its own on macOS and Linux and connects to nothing.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

SETTLE_S = 5
ANSI = re.compile(r"\x1b\[[0-9;]*m")

WINDOWS_SHOT = """
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$i.Save($env:SHOT)
"""


def take_picture(path):
    """A picture helps to judge the result; without one the test still counts."""
    if sys.platform == "darwin":
        command = ["screencapture", "-x", path]
    elif sys.platform == "win32":
        command = ["powershell", "-NoProfile", "-Command", WINDOWS_SHOT]
    else:
        command = ["import", "-window", "root", path]
    try:
        subprocess.run(command, check=True, timeout=30, env={**os.environ, "SHOT": path})
    except (OSError, subprocess.SubprocessError) as err:
        print(f"no picture: {err}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--shot", help="save a picture of the screen here")
    parser.add_argument("--needs-map", action="store_true", help="fail when the map didn't start")
    parser.add_argument("--wait", type=int, default=120, help="seconds to wait for the start")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        env = {**os.environ}
        if sys.platform != "win32":
            env = {k: v for k, v in env.items() if not k.startswith("XDG_") or k == "XDG_RUNTIME_DIR"}
            env["HOME"] = home
        app = subprocess.Popen(
            args.command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", errors="replace",
        )
        lines = []

        def read():
            for line in app.stderr:
                lines.append(ANSI.sub("", line.rstrip()))

        threading.Thread(target=read, daemon=True).start()
        try:
            end = time.monotonic() + args.wait
            started = None
            while started is None and time.monotonic() < end and app.poll() is None:
                time.sleep(0.2)
                started = next((line for line in list(lines) if "start finished" in line), None)
            if started:
                time.sleep(SETTLE_S)
            if args.shot:
                take_picture(args.shot)
            code = app.poll()
        finally:
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(10)
                except subprocess.TimeoutExpired:
                    app.kill()

    print("\n".join(lines[-40:]))
    if started is None:
        sys.exit(f"FAILED: not started within {args.wait} s" if code is None else f"FAILED: ended before it started, exit code {code}")
    if code is not None:
        sys.exit(f"FAILED: ended by itself after the start, exit code {code}")
    if "map_ms" not in started:
        print("The map didn't start.")
        if args.needs_map:
            sys.exit("FAILED: no map")
    print("PASSED:", started[started.index("start finished"):])


if __name__ == "__main__":
    main()
