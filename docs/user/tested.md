# What was tested, and on what

Most of the app was tested only in ArduPilot's simulator. In December 2026 it was also tested on **one real drone, on a bench. It never left the ground.**

| | |
|---|---|
| Vehicle | Quadcopter, 3-inch, 3S battery |
| Flight controller | SpeedyBee F405 V4 (`speedybeef4v4`) |
| ArduPilot | Copter 4.6.0-dev for most tests; 4.7.3 for the most important ones again (over USB) and for the first setup guide (over USB and ELRS) |
| Links | USB, and WiFi (UDP) from an ELRS 2.4 GHz transmitter in MAVLink mode |
| Computer | macOS for everything below; Windows 11 (26H2) and Ubuntu 26.04 for [a shorter list](#tested-on-windows-and-linux) over USB |

## Tested on that drone

- **Connecting** over USB and ELRS, losing the link and coming back.
- **Live values:** horizon, heading, battery, radio channels. The GPS page was opened on the bench, not used to navigate.
- **Setup:** all pages under Flight Controller and Sensors open without an error. Accelerometer and level calibration were done. A compass calibration was started and stopped, never finished and saved.
- **Parameters:** download, compare, and writing single values, also with the hold while armed.
- **Motor test,** without propellers: also with the cable pulled, the WiFi left and the transmitter off while a motor turned.
- **Guided mapping:** one full round over USB and one over ELRS.
- **Arm, disarm and emergency stop** at idle, and what happens when the radio or the app is lost.
- **Missions, fences and rally points:** written and read back over USB, never flown.
- **Vehicle logs and files:** lists and a small log over USB and over ELRS. Large logs ended early, because the drone's memory card was failing; the app warns when that happens.
- **First setup guide,** steps 1 to 8: what it shows fits the drone, also after a pulled cable and a restart. The values it writes were read back and kept over a restart. With the radio lost it said that nothing was written, and it writes nothing while armed.
- **Arming checks:** turned on from the app, and the reasons it shows for each.
- **Motor emergency stop switch** on the transmitter: it stopped a motor test over USB and ELRS, and the idling motors of the armed drone over ELRS.
- **Radio failsafe:** with the transmitter off, the armed drone disarmed on the ground.
- **Flashing:** 4.6.0-dev to 4.7.3, back to 4.6.3 and to 4.7.3 again, and a repair after the cable was pulled halfway. One board doesn't prove the others, so flashing stays **experimental**.

## Tested on Windows and Linux

With the same drone, following [this list](../COMPUTER_TESTING.md), on:

- one Windows 11 computer (26H2, 2560×1440 at 100 %), with the installer;
- one Ubuntu 26.04 computer (Wayland, NVIDIA driver 580.159.03), with the `.deb` and the AppImage.

What was tested on both:

- **Installing, starting and the windows of the app.**
- **Over the network:** a simulator on another computer, over UDP.
- **Over USB:** connecting, reading and writing parameters, restarting the drone, coming back after a pulled cable, and a firmware **test run**, which writes nothing. Nothing was flashed.
- **Motor test,** without propellers: the motor stops with the slider and with Stop, when the window is minimised, another window is active, the screen is locked, the page is left, the cable is pulled or the app is closed.

ELRS was not tried on either. Other ground stations had been used on the Windows computer before, so we don't know whether a new one asks for a USB driver. On the Ubuntu computer the user was already in the group `dialout`, so what the app says without that permission was not seen there; do that step of [Install](install.md). With NVIDIA's driver on Linux the app has [a known problem](problems.md).

## Tested only in the simulator

- Everything in the air: takeoff, landing, RTL, Fly here, missions.
- Planes, QuadPlanes, rovers and boats.
- Two vehicles on one link.
- **QuickTune:** installation, tuning, saving and putting back. The flight controller we have can't run it.
- **First setup:** the values it writes, landing on each failsafe, and frames, ESCs and receivers that our drone doesn't have (partly with made-up data only).
- Radio channels over MAVLink from a vehicle that doesn't report the signal.

## Not tested on a real vehicle

- Other flight controllers, and telemetry radios with a serial port.
- Sensors that this drone doesn't have, such as optical flow and rangefinders.
- A setup write that is cut off halfway through several values. In the simulator the guide says how many were written.

## Know before you rely on it

- **With ELRS in MAVLink mode, ArduPilot's ground station failsafe doesn't notice that the app is gone** while the transmitter is on. The radio failsafe still works. We saw this on 4.6.0-dev.
- **Over ELRS the transmitter and the app share one radio.** Losing it cuts both.
- After writing a setting that matters, restart the vehicle and read it again. This drone once lost settings that it had confirmed.
