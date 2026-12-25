#!/usr/bin/env python3
"""Drives the test copy of the app. The test scripts import it; by hand:

    bench.py run                                     start the test copy, until Ctrl-C
    bench.py '{"op": "go", "hash": "#/live"}' …      send commands to it, print the answers

The operations are in driver.js. Standard library only.
"""
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

RUN = pathlib.Path(__file__).resolve().parent / '.run'
PORT = 47821
STEPS = 'frame accel receiver modes motors battery failsafes compass ready quicktune'.split()
WRITES = ('params_set', 'vehicle_action', 'mission_upload')

_started = time.time()
_server = _app = None
results = []


def do(op, timeout=60, **args):
    """One operation in the test copy; returns its answer."""
    body = json.dumps({'op': op, 'timeout': timeout, **args}).encode()
    request = urllib.request.Request(f'http://127.0.0.1:{PORT}/do', body, {'x-bench': (RUN / 'token').read_text().strip()})
    try:
        with urllib.request.urlopen(request, timeout=timeout + 10) as answer:
            return json.loads(answer.read())
    except urllib.error.HTTPError as error:
        return {'http': error.code}


# --- Report

def say(*words):
    print(f'{time.time() - _started:6.1f}', *words, flush=True)


def check(name, ok, info=''):
    results.append((name, bool(ok)))
    say('PASS' if ok else 'FAIL', name, info)


def finish():
    """Closes everything this script started and prints the sum. Exits with 1 if a check failed."""
    failed = [name for name, ok in results if not ok]
    crashed = sys.exc_info()[0] is not None
    try:
        health = do('health', timeout=5)
        say('page errors', health.get('errors'), 'blocked by the guard', health.get('blocked'))
    except OSError as error:
        say('the test copy is gone:', error)
    app_stop()
    _server.terminate()
    say(len(results) - len(failed), 'of', len(results), 'pass', failed or '')
    if failed and not crashed:
        sys.exit(1)


# --- The test copy

def start():
    global _server
    here = pathlib.Path(__file__).resolve().parent
    _server = subprocess.Popen([sys.executable, here / 'server.py', str(PORT), RUN / 'token'], start_new_session=True)
    time.sleep(.6)
    if _server.poll() is not None:
        sys.exit(f'error: port {PORT} is taken; is another bench script running?')
    app_start()


def app_start():
    global _app
    binary = RUN / 'DroneSail Bench.app/Contents/MacOS/dronesail-gcs'
    if not binary.exists():
        _server.terminate()
        sys.exit('error: no test copy yet; run tools/bench/build.sh first')
    with open(RUN / 'app.log', 'w') as log:
        _app = subprocess.Popen([binary], stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    if not until(lambda: isinstance(do('health', timeout=2).get('w'), int), 40):
        raise RuntimeError('the test copy does not answer; see .run/app.log')


def app_stop():
    if _app and _app.poll() is None:
        _app.terminate()
        _app.wait(10)


def until(condition, seconds=15, every=.25):
    end = time.time() + seconds
    while time.time() < end:
        value = condition()
        if value:
            return value
        time.sleep(every)
    return None


# --- Pages

def go(step):
    """Opens a step of the first setup guide."""
    do('go', hash='#/settings/first-setup/' + step, ms=500)


def text(testid=None, **where):
    answer = do('text', **({'testid': testid} if testid else {}), **where)
    return answer if isinstance(answer, str) else ''


def html(testid, most=90000):
    answer = do('html', testid=testid, max=most)
    return answer if isinstance(answer, str) else ''


def has(testid):
    return bool(text(testid))


def flat(words):
    return words.replace('\n', ' | ')


def lines(pattern):
    return [line for line in text(sel='#app', max=9000).split('\n') if re.search(pattern, line, re.I)]


def click(testid=None, seconds=8, **where):
    where = {'testid': testid, **where} if testid else where
    answer = {}

    def pressed():
        nonlocal answer
        answer = do('click', **where)
        return 'ok' in answer

    if not until(pressed, seconds):
        raise RuntimeError(f'cannot click {where}: {answer}')
    return answer


def choose(testid, label=None):
    """Opens a drop-down and picks an option, the first one without a label."""
    click(sel=f'[data-testid={testid}] button[role=combobox]')
    click(label=label) if label else click(sel='[role=option]')


def states():
    """What the overview says about each step."""
    go('overview')
    until(lambda: has('first-setup-overview'), 6)
    links = re.findall(r'<a [^>]*>', html('first-setup-overview'))
    found = (re.search(r'overview-(\w+)"[^>]*data-state="(\w+)"', link) for link in links)
    return {match[1]: match[2] for match in found if match}


def shown_checks(step):
    """The checks of the page that is open."""
    return dict(re.findall(r'data-testid="check-(\w+)" data-state="(\w+)"', html('first-setup-' + step)))


def checks(step):
    go(step)
    time.sleep(.4)
    return shown_checks(step)


# --- The vehicle

def vehicle():
    vehicles = (do('snap') or {}).get('vehicles') or []
    return vehicles[0] if vehicles else {}


def settled(quiet_s=7, seconds=60, meanwhile=lambda: None):
    """Waits until the vehicle is heard, has started, and stayed so for a while."""
    since, end = None, time.time() + seconds
    while time.time() < end:
        meanwhile()
        v = vehicle()
        if v and not (v.get('stale') or v.get('starting') or v.get('restart_unknown')):
            since = since or time.time()
            if time.time() - since > quiet_s:
                return v
        else:
            since = None
        time.sleep(.3)
    raise RuntimeError('the vehicle did not settle')


def open_link(**config):
    request = {'config': config, 'stream_profile': 'normal', 'name': None}
    answer = do('invoke', cmd='open_link', args={'request': request})
    if 'ok' not in answer:
        raise RuntimeError(f'cannot connect: {answer}')


def calls(cmd):
    return [call for call in do('calls', n=4000) if call['cmd'] == cmd]


def params():
    """Reads the whole parameter list from the vehicle."""
    answer = do('invoke', cmd='params_download', args={'systemId': 1})
    return {p['name']: p['value'] for p in answer['ok']['list']['params']}


def set_param(name, value, held=False):
    return do('invoke', cmd='params_set', args={'systemId': 1, 'name': name, 'value': value, 'held': held})


def action(kind, **more):
    request = {'system_id': 1, 'action': {'kind': kind, **more}}
    return do('invoke', cmd='vehicle_action', args={'request': request}, timeout=40)


if __name__ == '__main__':
    if sys.argv[1:] == ['run']:
        start()
        print('The test copy runs. Ctrl-C closes it.', flush=True)
        try:
            _app.wait()
        except KeyboardInterrupt:
            pass
        app_stop()
        _server.terminate()
    elif sys.argv[1:]:
        for argument in sys.argv[1:]:
            answer = do(**json.loads(argument))
            print(answer if isinstance(answer, str) else json.dumps(answer, ensure_ascii=False))
    else:
        sys.exit(__doc__)
