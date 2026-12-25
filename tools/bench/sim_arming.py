#!/usr/bin/env python3
"""Sensors > Health against a simulator: which arming checks run, changing them, and what the vehicle says then.

Rehearses step G.21 of docs/DRONE_TESTING.md. With a folder as argument, keeps the page's HTML there at three window sizes.
"""
import pathlib
import re
import sys
import time

from bench import (action, calls, check, click, do, finish, has, html, open_link, params, say, set_param, settled,
                   start, text, until, vehicle)
from sim import Sim

NAME = 'ARMING_SKIPCHK'
ALL = 2 ** 20 - 1 << 1


def health():
    do('go', hash='#/settings/sensors/health', ms=500)
    until(lambda: has('arming-checks'), 10)


def prearm():
    return ((vehicle().get('telemetry') or {}).get('health') or {}).get('prearm')


def written():
    return [call['full']['value'] for call in calls('params_set') if call['full']['name'] == NAME]


def dots():
    found = re.findall(r'<span[^>]*data-testid="arming-result-\w+"[^>]*>', html('arming-checks'))
    return {re.search(r'arming-result-(\w+)', dot)[1]: re.search(r'data-state="(\w+)"', dot)[1] for dot in found}


def write():
    click('param-write')
    until(lambda: not has('param-write'), 10)


def tick(key):
    click(sel=f'[data-testid=arming-check-{key}] input')


sim = Sim(45)
try:
    start()
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)
    before = params()
    health()
    rows = set(re.findall(r'data-testid="arming-check-(\w+)"', html('arming-checks')))
    check('lists the checks of a copter', {'compass', 'gps', 'battery'} <= rows and 'airspeed' not in rows, sorted(rows))
    check('says that every check runs', 'Every check runs' in text('param-field-effect'))
    for width, height in ((1280, 800), (1024, 768), (1920, 1080)):
        do('size', w=width, h=height)
        time.sleep(.5)
        wide = do('overflow')
        check(f'nothing cut off at {width}', not wide['cut'], wide)

    tick('compass')
    time.sleep(1)
    check('a tick alone writes nothing', not written(), written())
    write()
    check('writes only the compass bit', written() == [4] and params()[NAME] == 4, written())
    check('names the skipped check', 'Compass' in text('param-field-effect'), text('param-field-effect'))

    click('arming-all-off')
    write()
    check('all off is written as -1', written()[-1] == -1 and params()[NAME] == -1)
    check('the vehicle says its checks are off', until(lambda: prearm() == 'checks_disabled', 10), prearm())
    check('the page says so too', until(lambda: 'arming checks off' in text('prearm-state').lower(), 5))

    tick('gps')
    write()
    check('one check on again leaves the others off', params()[NAME] == ALL - 8, params()[NAME])
    click('arming-all-on')
    write()
    after = params()
    check('all on is written as 0', after[NAME] == 0)
    check('the vehicle checks again', until(lambda: prearm() in ('passing', 'failing'), 10), prearm())
    changed = {name for name in before if before[name] != after.get(name)}
    check('no other setting was written', {call['full']['name'] for call in calls('params_set')} == {NAME}, sorted(changed))

    check('all dots are green when the vehicle is ready', until(lambda: (sim.send(), prearm() == 'passing' and set(dots().values()) == {'pass'})[1], 30), dots())
    throttle, sim.channels[2] = sim.channels[2], 900
    check('low throttle signal: radio control is red', until(lambda: (sim.send(), dots().get('rc') == 'fail')[1], 20), text('arming-check-rc'))
    check('only that dot is red', [key for key, state in dots().items() if state == 'fail'] == ['rc'], dots())
    if sys.argv[1:]:
        for width, height in ((1280, 800), (1024, 768), (1920, 1080)):
            do('size', w=width, h=height)
            time.sleep(.4)
            sim.send()
            wide = do('overflow')
            check(f'a reason is not cut off at {width}', not wide['cut'], wide['cut'])
            pathlib.Path(sys.argv[1], f'health-{width}.html').write_text(do('html', sel='#app', max=900000))
    tick('rc')
    write()
    check('a check turned off is grey', until(lambda: (sim.send(), dots().get('rc') == 'off')[1], 5), dots())
    check('ready without it', until(lambda: (sim.send(), text('prearm-state').lower() == 'ready to arm')[1], 15), text('prearm-state'))
    tick('rc')
    write()
    seen, end = [], time.time() + 6
    while time.time() < end:
        sim.send()
        now = (text('prearm-state').lower(), dots().get('rc'))
        if now not in seen:
            seen.append(now)
        time.sleep(.1)
    check('just turned on: never "ready" or green from the old answer',
          seen[-1] == ('not ready to arm', 'fail') and not any(s == 'ready to arm' or dot == 'pass' for s, dot in seen), seen)
    sim.channels[2] = throttle
    check('then green again', until(lambda: (sim.send(), dots().get('rc') == 'pass')[1], 40), dots())
    # Armed, the change needs a hold.
    until(lambda: (sim.send(), prearm() == 'passing')[1], 60)
    say('arm', action('arm'))
    if until(lambda: (sim.send(), vehicle().get('armed'))[1], 5):
        tick('compass')
        check('armed: Hold instead of Write', until(lambda: has('param-write-hold'), 3) and not has('param-write'))
        check('armed: nothing written by the tick', params()[NAME] == 0)
        action('disarm')
    else:
        check('armed for the last check', False)
finally:
    sim.stop()
    finish()
