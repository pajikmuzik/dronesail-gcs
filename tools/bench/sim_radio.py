#!/usr/bin/env python3
"""First setup guide against a simulator: switches, writing while armed, the stop switch, a lost radio.

Steps G.12, G.13, G.16, G.17 and G.18 of docs/DRONE_TESTING.md. It arms and stops the simulated motors.
"""
import re
import time

from bench import (action, calls, check, click, do, finish, flat, go, has, html, lines, open_link, params, say,
                   set_param, settled, start, text, until, vehicle)
from sim import Sim

STOP_CHANNEL = 10
MOTOR_EMERGENCY_STOP = 31  # RCn_OPTION
LOW, HIGH = 1000, 1900


def armed():
    return bool(vehicle().get('armed'))


def arm():
    answer, end = None, time.time() + 25
    while time.time() < end:
        sim.send()
        answer = action('arm')
        if until(armed, 2):
            return True
        time.sleep(1.5)
    say('not armed:', answer, lines('PreArm|Arm:')[:4])
    return False


sim = Sim(41)
try:
    start()
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)

    go('modes')
    until(lambda: has('switches-card'), 20)
    roles = sorted(set(re.findall(r'switch-(\w+)-find', html('switches-card'))))
    stop = next(role for role in roles if 'stop' in role.lower())
    click(f'switch-{stop}-find')
    sim.send(6)
    sim.switch(STOP_CHANNEL, HIGH)
    row = flat(text('switch-' + stop))
    check('G.12 Find names the switch that moved', re.search(rf'\b{STOP_CHANNEL}\b', row), row)
    sim.switch(STOP_CHANNEL, LOW)

    click('switches-open')
    click('switches-write')
    until(lambda: has('switches-written') or has('switches-failed'), 15)
    check('G.13 the stop switch is written to its channel',
          params()[f'RC{STOP_CHANNEL}_OPTION'] == MOTOR_EMERGENCY_STOP)

    go('failsafes')
    click('failsafes-open')
    sent = len(calls('params_set'))
    check('armed for G.16', arm())
    time.sleep(1)
    answer = do('click', testid='failsafes-write')
    check('G.16 Write is off while armed', 'disabled' in answer or 'missing' in answer, answer)
    check('G.16 no write left the app', len(calls('params_set')) == sent)

    do('go', hash='#/live', ms=600)
    sim.switch(STOP_CHANNEL, HIGH)
    seen = until(lambda: lines(r'E.?Stop|Emergency'), 5) or []
    check('G.17 the drone names the stop switch', seen, seen[:4])
    check('G.17 it stays armed, as the plan warns', armed())
    action('disarm')
    check('disarmed', until(lambda: not armed(), 5))
    sim.switch(STOP_CHANNEL, LOW)

    check('armed for G.18', arm())
    since = time.time()
    set_param('SIM_RC_FAIL', 1, held=True)
    check('G.18 a lost radio disarms on the ground', until(lambda: not armed(), 6), f'{time.time() - since:.1f} s')
    seen = until(lambda: lines('Radio Failsafe'), 5) or []
    check('G.18 by the radio failsafe', seen, seen[:3])
finally:
    sim.stop()
    finish()
