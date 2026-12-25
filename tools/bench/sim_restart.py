#!/usr/bin/env python3
"""First setup guide against a simulator: what the guide claims after a silence and after a restart (G.6).

    sim_restart.py radio   the connection stays, like a radio's: a dropout, then a restart
    sim_restart.py cable   the restart cuts the connection, like a pulled USB cable
"""
import socket
import sys
import threading
import time

from bench import calls, check, finish, go, open_link, say, settled, shown_checks, start, until, vehicle
from sim import Sim

AWAY_S = 7


class Relay:
    """Keeps the app's connection open while the simulator behind it restarts."""

    def __init__(self, port):
        self.silent = False
        self._target = port
        listener = socket.create_server(('127.0.0.1', 0))
        self.port = listener.getsockname()[1]
        threading.Thread(target=self._serve, args=(listener,), daemon=True).start()

    def _serve(self, listener):
        app, _ = listener.accept()
        while True:
            try:
                simulator = socket.create_connection(('127.0.0.1', self._target), 1)
                simulator.settimeout(None)
            except OSError:
                time.sleep(.2)
                continue
            threading.Thread(target=self._pump, args=(app, simulator, False), daemon=True).start()
            self._pump(simulator, app, True)
            simulator.close()

    def _pump(self, source, target, down):
        try:
            while data := source.recv(65536):
                if not (down and self.silent):
                    target.sendall(data)
        except OSError:
            pass


def reads():
    """Finished reads of the whole parameter list."""
    return len([call for call in calls('params_download') if 'ms' in call])


def claims():
    return shown_checks('failsafes')


def restart(name):
    states, before = claims(), reads()
    sim.stop()
    time.sleep(AWAY_S)
    check(f'{name}: nothing claimed while away', not claims())
    sim.start()
    since, early, now = time.time(), [], {}
    while time.time() - since < 45:
        now, read = claims(), reads() > before
        if now and not read:
            early.append(now)
        if now and read:
            break
        time.sleep(.1)
    check(f'{name}: no old state before the list is read again', not early, early[:2])
    took = time.time() - since
    time.sleep(2)
    check(f'{name}: the same states afterwards, and they stay', now == states == claims(), f'{took:.1f} s')


mode = sys.argv[1] if len(sys.argv) == 2 else ''
if mode not in ('radio', 'cable'):
    sys.exit(__doc__)
sim = Sim(42)
try:
    start()
    relay = Relay(sim.port) if mode == 'radio' else None
    open_link(kind='tcp', host='127.0.0.1', port=relay.port if relay else sim.port)
    settled(quiet_s=14, meanwhile=sim.send)
    go('failsafes')
    if not until(claims, 30):
        raise RuntimeError('the page shows no states')
    if relay:
        states, boots, before = claims(), vehicle()['reboots'], reads()
        relay.silent = True
        time.sleep(AWAY_S)
        check('dropout: nothing claimed while away', not claims())
        relay.silent = False
        since = time.time()
        until(claims, 15, .1)
        say('back after', round(time.time() - since, 1), 's')
        check('dropout: the same states, no restart', claims() == states and vehicle()['reboots'] == boots)
        time.sleep(1)
        check('dropout: the list is not read again', reads() == before)
    restart(mode)
finally:
    sim.stop()
    finish()
