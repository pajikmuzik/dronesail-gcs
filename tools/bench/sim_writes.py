#!/usr/bin/env python3
"""First setup guide against a simulator: a reviewed write, a write that is cut off, a reboot.

Steps G.8, G.9 and G.11 of docs/DRONE_TESTING.md.
"""
import re
import time

from bench import (action, calls, check, click, finish, go, has, html, lines, open_link, params, say, set_param,
                   settled, start, until, vehicle)
from sim import Sim


def changed(before, after):
    return {name: (value, after.get(name)) for name, value in before.items() if value != after.get(name)}


sim = Sim(43)
try:
    start()
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)

    go('failsafes')
    click('failsafes-open')
    rows = set(re.findall(r'data-testid="failsafes-row-(\w+)"', html('failsafes')))
    check('G.8 the review offers the three values that differ',
          rows == {'BATT_FS_CRT_ACT', 'FS_GCS_ENABLE', 'FS_OPTIONS'}, sorted(rows))
    before, sent = params(), len(calls('params_set'))
    click(sel='[data-testid=failsafes-row-FS_GCS_ENABLE] input')
    click('failsafes-write')
    until(lambda: has('failsafes-written') or has('failsafes-failed'), 20)
    written = [call['full']['name'] for call in calls('params_set')[sent:]]
    after = params()
    check('G.8 only the ticked row is written', written == ['BATT_FS_CRT_ACT'] and has('failsafes-written'), written)
    check('G.8 the unticked rows stay', after['BATT_FS_CRT_ACT'] == 1 and all(
        before[name] == after[name] for name in ('FS_GCS_ENABLE', 'FS_OPTIONS')), changed(before, after))

    set_param('BATT_FS_CRT_ACT', 0)
    go('ready')
    go('failsafes')
    click('failsafes-open')
    sim.freeze()
    click('failsafes-write')
    # The review closes when the vehicle is lost; a message says how far the write came.
    said = until(lambda: lines(r'\d of \d values written'), 20, .2)
    check('G.9 a cut write says how much was written', said == ['0 of 2 values written'], said)
    check('G.9 it is not called written', not has('failsafes-written'))
    sim.thaw()
    settled(meanwhile=sim.send)

    set_param('BATT_FS_CRT_ACT', 1)
    before, boots = params(), vehicle()['reboots']
    say('reboot', action('reboot'))
    if not until(lambda: vehicle().get('reboots', boots) != boots, 40):
        raise RuntimeError('no reboot seen')
    settled(meanwhile=sim.send)
    after = params()
    kept = [name for name in before if re.match(r'FS_|BATT_FS|RC\d+_OPTION|AHRS_ORIENTATION', name)]
    check('G.11 the values are kept over a reboot', kept and all(before[name] == after[name] for name in kept))
finally:
    sim.stop()
    finish()
