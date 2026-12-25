#!/usr/bin/env python3
"""Takes the pictures of the user guide from the test copy and a simulator: pictures.py [NAME ...]

Needs `cwebp` (Homebrew: webp) and, for the terminal, macOS's permission to record the screen; only the test copy's
own window is read. The simulator flies at ArduPilot's default place, so no picture shows a real position.
Look at every picture before you commit it.
"""
import math
import pathlib
import shutil
import subprocess
import sys
import time

import bench
from bench import RUN, action, app_start, app_stop, click, do, finish, has, open_link, params, say, settled, start, until, vehicle
from sim import Sim

REPO = pathlib.Path(__file__).resolve().parents[2]
OUT = REPO / 'docs/user/images'
WIDTH, HEIGHT = 1280, 800
TITLE_BAR = 32  # points; it has the test copy's name and is cut off
HOME = (-35.363261, 149.165230)
WAYPOINT, RTL, TAKEOFF = 16, 20, 22  # MAV_CMD
GUIDED = 4  # Copter's mode number
wanted = sys.argv[1:]


def picture(name, wait=1.0):
    if wanted and name not in wanted:
        return
    time.sleep(wait)
    while 'ok' in do('click', sel='[data-toasts] button'):  # notes in the corner
        time.sleep(.5)
    window = subprocess.run(['swift', REPO / 'tools/bench/window.swift', str(bench._app.pid)],
                            capture_output=True, text=True, check=True).stdout.strip()
    shot = RUN / 'shot.png'
    subprocess.run(['screencapture', '-x', '-o', '-l', window, shot], check=True)
    size = subprocess.run(['sips', '-g', 'pixelWidth', '-g', 'pixelHeight', shot], capture_output=True, text=True).stdout
    wide, high = (int(line.split()[-1]) for line in size.strip().split('\n')[1:])
    bar = TITLE_BAR * wide // WIDTH
    subprocess.run(['cwebp', '-quiet', '-q', '82', '-crop', '0', str(bar), str(wide), str(high - bar), '-resize', '1600', '0',
                    '-noalpha', '-metadata', 'none', shot, '-o', OUT / f'{name}.webp'], check=True)
    say('picture', name, (OUT / f'{name}.webp').stat().st_size // 1024, 'KB')


def place(north_m, east_m):
    return HOME[0] + north_m / 111320, HOME[1] + east_m / (111320 * math.cos(math.radians(HOME[0])))


def item(command, north_m=None, east_m=None, alt_m=30):
    lat, lon = place(north_m, east_m) if north_m is not None else (0, 0)
    return {'command': command, 'frame': 'relative', 'param1': 0, 'param2': 0, 'param3': 0, 'param4': 0,
            'lat_deg': lat, 'lon_deg': lon, 'alt_m': alt_m, 'autocontinue': True}


def page(address):
    do('go', hash='#/' + address, ms=700)


def flight():
    """Everything that needs a vehicle."""
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)
    params()
    route = [item(WAYPOINT, 0, 0, 0), item(TAKEOFF, 0, 0, 30), item(WAYPOINT, 130, -60), item(WAYPOINT, 150, 60),
             item(WAYPOINT, 70, 115), item(WAYPOINT, -30, 100), item(WAYPOINT, -60, 0), item(RTL, alt_m=0)]
    answer = do('invoke', cmd='mission_upload', args={'systemId': 1, 'missionType': 'mission', 'items': route})
    if 'ok' not in answer:
        raise RuntimeError(f'mission not written: {answer}')
    until(lambda: (sim.send(), ((vehicle().get('telemetry') or {}).get('health') or {}).get('prearm') == 'passing')[1], 60)
    for name, address in (('first-setup', 'settings/first-setup/overview'), ('health', 'settings/sensors/health'),
                          ('motors', 'settings/flight-controller/motors'), ('parameters', 'settings/parameters')):
        page(address)
        sim.send()
        picture(name, 2)
    if wanted and not {'plan', 'live'} & set(wanted):
        return
    page('plan')
    click('plan-read')
    do('click', testid='plan-row', nth=3)
    picture('plan', 5)
    if wanted and 'live' not in wanted:
        return

    page('live')
    action('set_mode', custom_mode=GUIDED)
    action('arm')
    if not until(lambda: (sim.send(), vehicle().get('armed'))[1], 8):
        raise RuntimeError('the vehicle did not arm')
    say('takeoff', action('takeoff', alt_rel_m=30))
    until(lambda: (sim.send(), ((vehicle().get('telemetry') or {}).get('position') or {}).get('alt_rel_m', 0) > 28)[1], 30)
    say('mission', action('start_mission'))
    sim.channels[2] = 1500  # the stick in the middle, as a pilot would hold it
    # By now the messages from the start, with this computer's name, have scrolled out of the list.
    sim.send(320)
    picture('live', 0)


def log():
    """A log of the tests, for a moment in the folder of the saved ones."""
    documents = pathlib.Path.home() / 'Documents'
    folder = next(f for f in (documents / n / 'logs' for n in ('DRC GCS', 'DroneSail GCS')) if f.is_dir())
    copy = folder / 'copter-flight.bin'
    if copy.exists():
        raise RuntimeError(f'{copy} is already there')
    shutil.copy(REPO / 'crates/gcs-log/tests/fixtures/copter-flight.bin', copy)
    try:
        page('settings/logs/saved')
        click(sel='[aria-label="Open copter-flight.bin"]')
        until(lambda: has('log-fields'), 20)
        picture('log', 5)
    finally:
        copy.unlink()


OUT.mkdir(parents=True, exist_ok=True)
sim = old = None
try:
    start()
    old = do('invoke', cmd='get_settings', args={})['ok']
    do('invoke', cmd='set_settings', args={'settings': {'theme': 'dark'}})
    app_stop()
    app_start()
    do('size', w=WIDTH, h=HEIGHT + TITLE_BAR)
    until(lambda: has('safety-notice'), 10)
    picture('safety-notice', 3)
    click('safety-understand')
    if until(lambda: has('guide-skip'), 2):
        click('guide-skip')
    page('live')
    click(label='Connect')
    click(label='UDP')  # Serial and SITL show names from this computer
    picture('connect', 3)
    page('settings/preferences/general')
    if not wanted or 'log' in wanted:
        log()
    if not wanted or set(wanted) - {'safety-notice', 'connect', 'log'}:
        sim = Sim(47)
        flight()
finally:
    if old:
        do('invoke', cmd='set_settings', args={'settings': old})
    if sim:
        sim.stop()
    finish()
