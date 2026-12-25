# DroneSail GCS user guide

DroneSail GCS is a ground control station for vehicles that run [ArduPilot](https://ardupilot.org): multicopters, planes, QuadPlanes, rovers and boats.

![The Live view during a simulated flight](images/live.webp)

> **This is alpha software, and it controls real aircraft.** It can have faults, also in functions that worked before. **The pilot is always responsible** for the vehicle, for people and property around it, and for the rules where it flies. Keep an RC transmitter ready to take over: the app must never be the only way to control a vehicle. Test every function with the propellers off first. You use the app at your own risk, and as far as the law allows, the author and contributors are not responsible for any harm that comes from it.

1. [Install](install.md)
2. [Connect](connect.md): USB, radio, network or the simulator
3. [First setup of a new multicopter](first-setup.md): step by step, up to a basic tune with QuickTune
4. [Set up the vehicle](setup.md): frame, motors, radio, calibration, failsafes
5. [Fly](fly.md): the Live view
6. [Plan](plan.md): missions, fences and rally points
7. [Logs and files](logs.md)
8. [Firmware](firmware.md)
9. [Problems](problems.md)
10. [What was tested, and on what](tested.md)

## The app in one minute

The bar at the bottom has three buttons: the view you are not in (Live or Plan), **Connect** in the middle, and **Settings**.

| Key | Opens |
|---|---|
| **L** | Live |
| **P** | Plan |
| **C** | Connect |
| **,** (or **⌘,** / **Ctrl ,**) | Settings |
| **Esc** | Back from Settings |

- A value the app doesn't know shows as **—**, never as 0. A value that is too old is greyed out.
- Arming, takeoff, starting a mission and the emergency stop must be **held** or confirmed. Flight modes (also **AUTO**), **Land**, **RTL** and **Fly here** are sent at once, with one tap.
- At the first start the app shows a [safety notice](images/safety-notice.webp), then a short guide. Both can be opened again at **Settings → Preferences → General**.
- **Report a bug** is at the bottom of the list in Settings.
