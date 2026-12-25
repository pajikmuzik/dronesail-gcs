"""An ArduCopter simulator for the bench scripts, with its own folder and ports, away from TCP 5760.

Uses the binary that tools/sitl/start-copter.sh builds. The failsafe and switch values are those of the
drone in docs/DRONE_TESTING.md.
"""
import os
import pathlib
import shutil
import signal
import socket
import struct
import subprocess
import time

from bench import RUN

ARDUPILOT = pathlib.Path(os.environ.get('ARDUPILOT_DIR') or pathlib.Path(__file__).resolve().parents[3] / 'ardupilot-src')
LOCATION = os.environ.get('SITL_LOCATION', '-35.363261,149.165230,584,353')
VALUES = '''FS_THR_ENABLE 3
FS_GCS_ENABLE 0
BATT_FS_LOW_ACT 1
BATT_FS_CRT_ACT 0
FS_EKF_ACTION 1
FS_OPTIONS 16
DISARM_DELAY 10
RC5_OPTION 153
RC7_OPTION 0
RC8_OPTION 17
RC9_OPTION 28
BATT_LOW_VOLT 9.5
BATT_CRT_VOLT 9.3
BATT_CAPACITY 2500
MOT_BAT_VOLT_MAX 12.6
MOT_BAT_VOLT_MIN 9.0
FLTMODE_CH 6
'''


class Sim:
    def __init__(self, instance):
        self.port = 5760 + 10 * instance
        self._rc = ('127.0.0.1', 5501 + 10 * instance)
        self._socket = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self._instance = instance
        self._process = None
        # Sticks in the middle, throttle down, channel 6 in a mode that can be armed.
        self.channels = [1500, 1500, 1000, 1500, 1000, 1800] + [1000] * 10
        self.folder = RUN / f'sim-{instance}'
        shutil.rmtree(self.folder, ignore_errors=True)
        self.folder.mkdir(parents=True)
        (self.folder / 'drone.parm').write_text(VALUES)
        self.start()

    def start(self):
        binary = ARDUPILOT / 'build/sitl/bin/arducopter'
        if not binary.exists():
            raise SystemExit(f'error: {binary} is missing; run tools/sitl/start-copter.sh once, or set ARDUPILOT_DIR')
        defaults = f'{ARDUPILOT}/Tools/autotest/default_params/copter.parm,{self.folder}/drone.parm'
        with open(self.folder / 'log.txt', 'a') as log:
            self._process = subprocess.Popen(
                [binary, '--model', 'quad', '--speedup', '1', '-I', str(self._instance), '--sysid', '1',
                 '--home', LOCATION, '--defaults', defaults],
                cwd=self.folder, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(40):
            time.sleep(.25)
            self.send()
            # Looks from outside: a connection of our own would take the simulator's only one.
            if subprocess.run(['lsof', '-nP', f'-iTCP:{self.port}', '-sTCP:LISTEN'], capture_output=True).stdout:
                return
        self.stop()
        raise SystemExit('error: the simulator did not start; see ' + str(self.folder / 'log.txt'))

    def stop(self):
        """Like pulling the battery."""
        self._process.kill()
        self._process.wait()

    def freeze(self):
        """Silent, but the connection stays: like a radio out of range."""
        os.kill(self._process.pid, signal.SIGSTOP)

    def thaw(self):
        os.kill(self._process.pid, signal.SIGCONT)

    def send(self, times=1):
        """Sends the sticks and switches, once or for a while."""
        for i in range(times):
            if i:
                time.sleep(.1)
            self._socket.sendto(struct.pack('<16H', *self.channels), self._rc)

    def switch(self, channel, pwm):
        self.channels[channel - 1] = pwm
        self.send(12)
