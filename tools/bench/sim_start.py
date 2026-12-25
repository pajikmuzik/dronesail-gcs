#!/usr/bin/env python3
"""The first start against a simulator: the safety notice, the guide after it, and both out of the way of an armed vehicle."""
from bench import (action, app_start, app_stop, check, click, do, finish, has, open_link, settled, start, text, until,
                   vehicle)
from sim import Sim


def settings():
    return do('invoke', cmd='get_settings', args={})['ok']


def restart(**changes):
    """Changes the test copy's settings, then starts it again, like somebody who opens the app."""
    answer = do('invoke', cmd='set_settings', args={'settings': {**settings(), **changes}})
    if 'ok' not in answer:
        raise RuntimeError(f'settings not saved: {answer}')
    app_stop()
    app_start()


def connect():
    open_link(kind='tcp', host='127.0.0.1', port=sim.port)
    settled(meanwhile=sim.send)


def arm():
    end = until(lambda: (sim.send(), action('arm'), vehicle().get('armed'))[2], 60, 1)
    check('the vehicle is armed', end)


def notice():
    return has('safety-notice')


sim = Sim(46)
try:
    start()
    restart(safety_notice_accepted=False, first_run_guide_done=False)
    check('the notice opens at the first start', until(notice, 10))
    check('the guide waits for it', not has('guide-connect'))
    check('no other way to close it', not has('guide-skip') and 'Close' not in text(sel='[role=dialog]'))
    restart()
    check('not accepted: it comes again at the next start', until(notice, 10))

    connect()
    arm()
    check('it leaves when the vehicle arms', until(lambda: (sim.send(), not notice())[1], 5))
    check('that does not accept it', not settings()['safety_notice_accepted'])
    action('disarm')
    until(lambda: (sim.send(), not vehicle().get('armed'))[1], 10)
    check('it stays away after disarming', not notice())

    restart()
    until(notice, 10)
    click('safety-understand')
    check('accepted', until(lambda: settings()['safety_notice_accepted'], 5) and not notice())
    check('then the guide opens', until(lambda: has('guide-connect'), 5))
    click('guide-skip')
    restart()
    check('neither comes again', not until(lambda: notice() or has('guide-connect'), 4))

    do('go', hash='#/settings/preferences/general')
    click('open-safety')
    check('Preferences opens it again', until(notice, 5))
    click('safety-understand')
    check('and it closes', until(lambda: not notice(), 5))
    connect()
    arm()
    check('armed: Preferences does not open it', 'disabled' in do('click', testid='open-safety'))
    action('disarm')

    click('report-bug-open')
    check('Report a bug warns that reports are public', 'Reports are public' in text('report-bug'))
    click('open-log-folder')
    check('the log folder opens without an error', "Couldn't open" not in text(max=9000))
finally:
    sim.stop()
    finish()
