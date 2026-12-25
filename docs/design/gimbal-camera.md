# Gimbal and camera (design only)

- **Status:** design, not built. No milestone yet.
- ArduPilot facts are from the source at `d0846bf` (master, December 2026).

## Goal
Point the gimbal, take pictures and record from the Live view, and show what the gimbal does. The same buttons for every gimbal that ArduPilot supports.

## Which protocol
**The MAVLink gimbal protocol v2 and camera protocol, spoken to the autopilot.** ArduPilot is the gimbal manager. It drives the gimbal itself (`MNTn_TYPE`: servo, SToRM32, Siyi, Gremsy, Viewpro, Topotek and others) and the camera (`CAMn_TYPE`). The app never talks to a gimbal's own protocol.

| Need | Message | Source |
|---|---|---|
| Is there a gimbal, what can it do, its limits | `GIMBAL_MANAGER_INFORMATION` | `AP_Mount.cpp` `send_gimbal_manager_information` |
| Where it points | `GIMBAL_DEVICE_ATTITUDE_STATUS` | `send_gimbal_device_attitude_status` |
| Who controls it | `GIMBAL_MANAGER_STATUS` | `send_gimbal_manager_status` |
| Point at an angle, once | `MAV_CMD_DO_GIMBAL_MANAGER_PITCHYAW` as `COMMAND_INT`: angles in param 1 and 2, or rates in 3 and 4, the unused pair NaN | `handle_command_do_gimbal_manager_pitchyaw` |
| Move while dragging | `GIMBAL_MANAGER_SET_PITCHYAW`, no answer | `handle_gimbal_manager_set_pitchyaw` |
| Take or give back control | `MAV_CMD_DO_GIMBAL_MANAGER_CONFIGURE`, −2 takes it, −3 gives it back | `AP_Mount_Backend.cpp` |
| Look at a place on the map | `MAV_CMD_DO_SET_ROI_LOCATION`, `MAV_CMD_DO_SET_ROI_NONE` | |
| Camera, what it can do | `CAMERA_INFORMATION`, `CAMERA_SETTINGS`, `CAMERA_CAPTURE_STATUS`, `CAMERA_FOV_STATUS` | `AP_Camera.cpp` |
| Picture, video, zoom, focus | `MAV_CMD_IMAGE_START_CAPTURE`, `MAV_CMD_VIDEO_START_CAPTURE` and `…STOP…`, `MAV_CMD_SET_CAMERA_ZOOM`, `MAV_CMD_SET_CAMERA_FOCUS` | `AP_Camera.cpp` |

Things to know:
- **Retract and neutral** are flags of the same command and win over the angles. "Centre" in the app is neutral.
- **Yaw lock:** without the flag the yaw angle is relative to the vehicle, with it relative to north. The app shows which one is on.
- Taking control is a note, not a lock: ArduPilot follows the last command, whoever sent it. The app shows "Controlled by system N" and does not pretend to have exclusive control.
- The old `MAV_CMD_DO_MOUNT_CONTROL` is only for firmware without gimbal v2. We do not build it at first and say "needs newer firmware" instead.

## Design
1. **`gcs-core`:** a `gimbal` service. It asks once for the information messages, keeps one state per gimbal (`None` for unknown angles) and follows the camera. Single commands go through the existing command service, so each has an answer. Moving sends at most 10 messages a second and stops on release.
2. **Live view:** a panel that exists only if the vehicle reports a gimbal or camera. A pad to drag (rate, stops on release), Centre, Look down, Lock yaw, Picture, Record, zoom. The map menu gets "Look here" and "Stop looking". The map draws the camera's direction as a wedge when the field of view is known.
3. **Recording** shows the state from `CAMERA_CAPTURE_STATUS`, not the state of the button.
4. **Setup:** a page under Flight Controller with the type, limits and default mode (`MNTn_*`, `CAMn_*`), like the other parameter pages.

## Safety
Moving a gimbal is not dangerous in flight. On the ground, a gimbal can start suddenly after a type change, so the setup page says "keep clear". Look-here must not be mixed up with fly-here: another icon, another place in the menu.

## Tests
Decoding of flags and NaN; drag and release with a fake clock; SITL with a servo gimbal (`MNT1_TYPE=1`) and with a MAVLink one (`sim_vehicle.py --mavlink-gimbal`); a vehicle with none must show nothing.

## Open questions
- Which gimbals and cameras can we test on real hardware?
- Two gimbals at once: is that needed?
