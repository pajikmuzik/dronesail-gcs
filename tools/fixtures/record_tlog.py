#!/usr/bin/env python3
"""Records a short .tlog fixture from a running SITL with pymavlink.

pymavlink is an independent decoder: what it reports (vehicle type, mode
names, armed state) is written next to the log as <name>.expected.json, and
the Rust replay tests (crates/gcs-core/tests/replay.rs) must agree with it.

Usage (with SITL from tools/sitl/start-*.sh running):
    ../ardupilot-src/.venv/bin/python tools/fixtures/record_tlog.py \
        crates/gcs-core/tests/fixtures/copter.tlog --mode GUIDED --arm

--arm arms the vehicle, waits a moment and disarms it, so the log has armed
heartbeats. It only talks to a simulator on this machine: any other address
is refused.
"""

import argparse
import json
import time

from pymavlink import mavutil

LOCAL_URLS = ("tcp:127.0.0.1:", "tcp:localhost:", "udpin:127.0.0.1:", "udp:127.0.0.1:")
ARM_TIMEOUT_S = 120


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", help="path of the .tlog to write")
    parser.add_argument("--url", default="tcp:127.0.0.1:5760")
    parser.add_argument("--seconds", type=float, default=12, help="recording time after the last action")
    parser.add_argument("--mode", help="switch to this mode (pymavlink name, e.g. GUIDED, QSTABILIZE)")
    parser.add_argument("--arm", action="store_true", help="arm, hold 3 s, then disarm (SITL only)")
    args = parser.parse_args()
    if not args.url.startswith(LOCAL_URLS):
        parser.error("only a local simulator is allowed")

    link = mavutil.mavlink_connection(args.url, source_system=255, source_component=190)
    link.setup_logfile(args.out, mode="wb")  # every received frame, tlog format
    heartbeat = link.wait_heartbeat(timeout=60)
    if heartbeat is None:
        raise SystemExit("no heartbeat")
    link.mav.request_data_stream_send(
        link.target_system, link.target_component, mavutil.mavlink.MAV_DATA_STREAM_ALL, 4, 1
    )

    seen = {"mav_type": heartbeat.type, "system_id": link.target_system, "modes": [], "armed_seen": False}
    last_gcs_heartbeat = 0.0

    def pump(until: float, stop=None) -> bool:
        """Reads messages until `until`; returns early when stop() is true."""
        nonlocal last_gcs_heartbeat
        while time.time() < until:
            now = time.time()
            if now - last_gcs_heartbeat >= 1:
                link.mav.heartbeat_send(
                    mavutil.mavlink.MAV_TYPE_GCS, mavutil.mavlink.MAV_AUTOPILOT_INVALID, 0, 0, 0
                )
                last_gcs_heartbeat = now
            msg = link.recv_match(type="HEARTBEAT", blocking=True, timeout=0.2)
            if msg and msg.get_srcSystem() == link.target_system and msg.get_srcComponent() == 1:
                mode = mavutil.mode_string_v10(msg)
                if not seen["modes"] or seen["modes"][-1] != mode:
                    seen["modes"].append(mode)
                if msg.base_mode & mavutil.mavlink.MAV_MODE_FLAG_SAFETY_ARMED:
                    seen["armed_seen"] = True
            if stop and stop():
                return True
        return False

    if heartbeat.type == mavutil.mavlink.MAV_TYPE_FIXED_WING:
        # A plain QuadPlane heartbeats as fixed wing; Q_ENABLE tells them apart.
        # (REQUEST_DATA_STREAM also makes ArduPilot announce its stream-rate
        # parameters, so wait for this one by name.)
        link.param_fetch_one("Q_ENABLE")
        seen["q_enable"] = None
        deadline = time.time() + 5
        while time.time() < deadline:
            value = link.recv_match(type="PARAM_VALUE", blocking=True, timeout=1)
            if value is not None and value.param_id == "Q_ENABLE":
                seen["q_enable"] = int(value.param_value)
                break

    pump(time.time() + 3)
    if args.mode:
        link.set_mode(args.mode)
        if not pump(time.time() + 10, lambda: seen["modes"][-1] == args.mode):
            raise SystemExit(f"mode {args.mode} not reached: {seen['modes']}")
    if args.arm:
        deadline = time.time() + ARM_TIMEOUT_S
        while not seen["armed_seen"]:
            if time.time() > deadline:
                raise SystemExit("could not arm (pre-arm checks?)")
            link.arducopter_arm()
            pump(time.time() + 3, lambda: seen["armed_seen"])
        pump(time.time() + 3)
        link.arducopter_disarm()
        pump(time.time() + 3, lambda: not link.motors_armed())
    pump(time.time() + args.seconds)
    link.close()

    with open(args.out.removesuffix(".tlog") + ".expected.json", "w") as f:
        json.dump(seen, f, indent=2)
        f.write("\n")
    print(json.dumps(seen))


if __name__ == "__main__":
    main()
