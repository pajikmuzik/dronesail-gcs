#!/usr/bin/env python3
"""Reads a real drone through the first setup guide, over USB. Writes nothing: the guard blocks it.

    drone_read.py PORT [SAVED.param]

Propellers off, flight battery unplugged. It opens every step at three window sizes and looks for page
errors and text that is cut off. With a saved parameter file it also lists every value that differs.
"""
import struct
import sys

from bench import (STEPS, WRITES, calls, check, checks, do, finish, go, has, open_link, params, say, settled, start,
                   states, vehicle)

SIZES = ((1280, 800), (1024, 768), (1920, 1080))
USB_BAUD = 115200
FLIGHT_BATTERY_V = 3


def as_float32(value):
    return struct.unpack('<f', struct.pack('<f', float(value)))[0]


def saved(path):
    with open(path) as file:
        rows = [line.strip().replace(',', ' ').split() for line in file if line.strip() and line[0] != '#']
    return {row[0]: as_float32(row[1]) for row in rows}


if len(sys.argv) not in (2, 3):
    sys.exit(__doc__)
start()
try:
    open_link(kind='serial', port=sys.argv[1], baud=USB_BAUD)
    settled(quiet_s=4)
    volt = (vehicle()['telemetry'].get('battery') or {}).get('voltage_v')
    if vehicle()['armed'] or volt is None or volt >= FLIGHT_BATTERY_V:
        raise RuntimeError(f'armed, or a flight battery may be plugged in ({volt} V): stopping')

    seen = states()
    check('the overview lists every step', set(seen) == set(STEPS), seen)
    for step in STEPS:
        found = checks(step)
        errors = do('health')['errors']
        check('opens: ' + step, (found or has('quicktune-none')) and not errors, (found, errors))

    for width, height in SIZES:
        do('size', w=width, h=height)
        cut, short = {}, {}
        for step in ['overview', *STEPS]:
            go(step)
            wide = do('overflow')
            if wide['cut']:
                cut[step] = wide['cut']
            if wide['ellipsis']:
                short[step] = wide['ellipsis']
        size = do('health')
        check(f'nothing cut off at {width}x{height}', not cut, (size['w'], size['h'], cut))
        say('  shortened with "…":', short)

    now = params()
    say(len(now), 'parameters read')
    if len(sys.argv) == 3:
        old = saved(sys.argv[2])
        say('different from the file:', {
            name: (old.get(name), now.get(name)) for name in sorted(set(old) | set(now))
            if name not in old or name not in now or old[name] != as_float32(now[name])})
    check('nothing was written', not any(calls(cmd) for cmd in WRITES))
finally:
    finish()
