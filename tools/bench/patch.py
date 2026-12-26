#!/usr/bin/env python3
"""Puts the guard and the driver into a built frontend. Called by build.sh.

    patch.py RUN_DIR

It stops the build if the app's code reaches the Rust core in any other way than the one it
replaces, so a test copy without a working guard can't be built. Standard library only.
"""
import json
import os
import pathlib
import secrets
import sys

from bench import PORT

BENCH = pathlib.Path(__file__).resolve().parent
RUN = pathlib.Path(sys.argv[1])
DIST = RUN / 'dist'
INVOKE = 'window.__TAURI_INTERNALS__.invoke('
BASE = f'http://127.0.0.1:{PORT}'

token = RUN / 'token'
if not token.exists():
    with open(os.open(token, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'w') as file:
        file.write(secrets.token_hex(16))

replaced = 0
for script in (DIST / 'assets').glob('*.js'):
    code = script.read_text()
    if INVOKE in code:
        replaced += code.count(INVOKE)
        code = code.replace(INVOKE, 'window.__guard(')
        script.write_text(code)
    if '__TAURI_INTERNALS__.invoke' in code:
        sys.exit(f'error: {script.name} calls the core past the guard')
if replaced != 1:
    sys.exit(f'error: expected one call to the core to put the guard on, found {replaced}')

driver = (BENCH / 'driver.js').read_text()
(DIST / 'driver.js').write_text(driver.replace('__BASE__', BASE).replace('__TOKEN__', token.read_text().strip()))
(DIST / 'guard.js').write_text((BENCH / 'guard.js').read_text())
index = DIST / 'index.html'
html = index.read_text()
if html.count('<head>') != 1:
    sys.exit('error: index.html has no single <head>')
index.write_text(html.replace('<head>', '<head><script src="/guard.js"></script><script src="/driver.js"></script>'))

# Its own identifier: settings, logs and recordings stay apart from the real app's.
app = json.loads((BENCH.parents[1] / 'src-tauri/tauri.conf.json').read_text())
(RUN / 'tauri.conf.json').write_text(json.dumps({
    'identifier': app['identifier'] + '.testbench',
    'productName': 'DroneSail Bench',
    'app': {
        'windows': [{**app['app']['windows'][0], 'title': 'DroneSail GCS (bench test)', 'width': 1280, 'height': 800}],
        'security': {
            'csp': app['app']['security']['csp'] + ' ' + BASE,  # connect-src is its last directive
            'capabilities': ['default', {
                'identifier': 'bench', 'windows': ['main'],
                'permissions': ['core:window:allow-set-size', 'core:window:allow-minimize'],
            }],
        },
    },
    # The bench must not become the released app.
    'plugins': {'updater': {'pubkey': '', 'endpoints': []}},
    'build': {'beforeBuildCommand': '', 'frontendDist': str(DIST)},
}, indent=2))
if not app['app']['security']['csp'].split(';')[-1].strip().startswith('connect-src'):
    sys.exit('error: connect-src is no longer the last part of the CSP')
print('Guard in place.')
