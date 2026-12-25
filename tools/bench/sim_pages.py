#!/usr/bin/env python3
"""First setup guide against a simulator: every step opens, and the pilot's confirmations.

Steps G.1, G.5 and G.7 of docs/DRONE_TESTING.md.
"""
import time

from bench import (STEPS, app_start, app_stop, check, checks, click, do, finish, has, open_link, set_param, settled,
                   start, states, until)
from sim import Sim

CONFIRM = {'frame': ('frame', 'orientation'), 'accel': ('level',)}


def connect():
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)
    until(lambda: checks('frame'), 30)


def confirm():
    for step, names in CONFIRM.items():
        for name in names:
            if checks(step).get(name) != 'done':
                click('confirm-' + name)


def turned():
    return checks('frame').get('orientation'), checks('accel').get('level')


sim = Sim(40)
try:
    start()
    connect()
    check('G.1 the overview lists every step', set(states()) == set(STEPS))
    for step in STEPS:
        page = checks(step) or has('quicktune-none') or has('first-setup-' + step)
        errors = do('health')['errors']
        check('G.1 opens: ' + step, page and not errors, errors or '')

    confirm()
    before = checks('frame')
    app_stop()
    app_start()
    connect()
    after = checks('frame')
    check('G.5 confirmations survive a restart of the app', before == after and after.get('frame') == 'done', after)

    first = turned()
    set_param('AHRS_ORIENTATION', 4)
    time.sleep(1.5)
    while_changed = turned()
    set_param('AHRS_ORIENTATION', 0)
    time.sleep(1.5)
    check('G.7 orientation and level ask again, then count again',
          first == turned() == ('done', 'done') and while_changed == ('check', 'check'), (first, while_changed))
finally:
    sim.stop()
    finish()
