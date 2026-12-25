#!/usr/bin/env python3
"""A motor test against a simulator: it stops when the app is no longer the window in front, and stays off.

Rehearses ADR 0033: another app in front, then the window minimised. Reads the simulator's own motor outputs.
"""
import subprocess
import time

from bench import RUN, calls, check, click, do, finish, open_link, say, settled, start, text, until, vehicle
from sim import Sim

APP = RUN / 'DroneSail Bench.app'
SLIDER = '[data-testid=motor-slider-M1] [role=slider]'
STOPPED_WITHIN_S = 2


def spinning():
    outputs = ((vehicle().get('telemetry') or {}).get('servo') or {}).get('outputs_us') or []
    return sum(1 for us in outputs[:4] if us and us > 1000)


def to_front():
    subprocess.run(['open', APP], check=True)
    time.sleep(2)


def spin():
    until(lambda: 'Ready' in text('motor-test-status') or 'Raise a slider' in text('motor-test-status'), 10)
    do('key', sel=SLIDER, key='PageUp')
    return until(lambda: spinning() == 1, 5)


def leaves(how, go_away):
    check(f'{how}: M1 turns first', spin(), text('motor-test-status'))
    time.sleep(2)
    check(f'{how}: M1 is held', spinning() == 1)
    since = time.time()
    go_away()
    # The simulator reports its outputs about twice a second.
    stopped = until(lambda: spinning() == 0, 6, every=.05)
    check(f'{how}: stops within {STOPPED_WITHIN_S} s', stopped and time.time() - since < STOPPED_WITHIN_S,
          f'{time.time() - since:.1f} s')
    time.sleep(3)
    to_front()
    time.sleep(2)
    check(f'{how}: stays off when the window is back', spinning() == 0 and '0%' in text('motor-slider-M1'))
    say('  ', text('motor-test-status'))
    check(f'{how}: says why', 'not the window in front' in text('motor-test-status'))


sim = Sim(46)
try:
    start()
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)
    do('invoke', cmd='set_page_streams', args={'systemId': 1, 'group': 'outputs', 'enabled': True})
    do('go', hash='#/settings/flight-controller/motors', ms=1500)
    click('motor-test-enable')
    click('motor-test-props')
    to_front()
    leaves('another app', lambda: subprocess.run(['open', '-a', 'Finder'], check=True))
    leaves('minimised', lambda: do('minimize'))
    say('motor commands:', [(c['full']['request']['action']['kind'], c.get('outcome')) for c in calls('vehicle_action')][-3:])
finally:
    sim.stop()
    finish()
