# Testing an installer on a real computer

GitHub installs and starts every build on clean machines. Those have no serial port, no real screen or graphics card, and nobody to answer the system's questions. This list covers that part, on **Windows and Linux**. It takes about an hour for each computer.

| Part | Needs | Moves a motor |
|---|---|---|
| A. Install and look | the computer | no |
| B. Over the network | a second computer with ArduPilot's simulator | no |
| C. The drone by USB | the drone, **propellers off, flight battery unplugged** | no |
| D. Motors | the drone strapped down, **propellers off**, battery | **yes** |

Do them in this order. For C and D the [safety rules](DRONE_TESTING.md#safety-rules) apply. **Don't start D while anything in C is open.**

**Write down for each step:** pass, fail or skipped. For a failure: what you clicked, what the screen showed, a picture, and the app's log ([where it is](user/problems.md#the-app)). Pictures and logs can hold positions and names, so look through them before you share them.

## Before

1. Write down the system and its version, the processor, the graphics card, the screen's resolution and its **scaling** (Windows: Settings → System → Display). On Linux also what this prints, `wayland` or `x11`:

   ```bash
   echo $XDG_SESSION_TYPE
   ```

2. Get the files: on GitHub under **Actions → Installers**, open the newest green run of the branch. At the bottom, under **Artifacts**, are `installers-windows-x64`, `installers-linux-x64` (`.deb`) and `installers-linux-x64-appimage`. You must be signed in. Unpack the zip.

## A. Install and look

### Windows

| # | Do | Pass when |
|---|---|---|
| A.1 | Double-click `DroneSail-GCS_…-setup.exe` | "Windows protected your PC" is expected: **More info → Run anyway**. Write down the exact words of any other message. If there is no way to go on (Smart App Control), **stop and report it; don't turn that protection off** |
| A.2 | Go through the installer | It never asks for an administrator |
| A.3 | Start the app from the Start menu | The safety notice, then the first-start guide. Note about how long it takes |

### Linux

Ubuntu, Debian and Mint: do both files; the AppImage needs Ubuntu 24.04 or as new a system. Other systems: only the AppImage.

| # | Do | Pass when |
|---|---|---|
| A.4 | In the folder with the files: `chmod +x DroneSail-GCS_*.AppImage`, then `./DroneSail-GCS_*.AppImage` | The safety notice, then the first-start guide. Note about how long it takes. The map moves as smoothly as in the installed app. If the window stays empty, copy what the terminal says |
| A.5 | Close it. `sudo apt install ./DroneSail-GCS_*.deb`, then start it from the list of apps | It starts, with its icon and name. A note about the user `_apt` is harmless |

Use the `.deb` for the rest if you have it.

### Both

| # | Do | Pass when |
|---|---|---|
| A.6 | Look at the window right after the start | All of it is on the screen, also the bar at the bottom. Text is sharp |
| A.7 | Make it as small as it goes, then maximise it. Open Live, Plan, and some pages in Settings each time | Nothing overlaps or is out of reach. No scrollbar lies on top of text |
| A.8 | Move and zoom the map for a minute; try the wheel, and a touch screen or touchpad if there is one | Smooth, no black or empty areas that stay |
| A.9 | Settings → Preferences: switch light and dark, change a unit. Maximise the window. Close and start the app | Your choices are still there, and the window is maximised again |
| A.10 | Settings → Logs → Saved Logs. Then **Report a bug** at the bottom left: **Open log folder**, and the button for GitHub | Folder and web page open. Send nothing |
| A.11 | Plan: press the open button (folder), then cancel | The system's own window opens and closes; the app goes on |
| A.12 | Turn the internet off, start the app, choose the layer **Offline map** | It starts; the world map shows |
| A.13 | Install the same file once more over the first one | Your settings from A.9 are still there |

## B. Over the network

Both computers must be in the same network. The second one runs the simulator; its scripts are for macOS and Linux ([how to set it up](DEVELOPMENT.md#sitl-simulated-vehicles)).

1. Find the address of the computer under test: `ipconfig` on Windows, `hostname -I` on Linux. It often starts with `192.168.`
2. In the app under test: **Connect → UDP → Listen**, port 14550, **Connect**. Only then start the simulator on the other computer, with that address:

   ```bash
   tools/sitl/start-copter.sh -- -A "--serial0=udpclient:192.168.1.20:14550"
   ```

| # | Do | Pass when |
|---|---|---|
| B.1 | Press Connect in the app | Windows may ask about its firewall: allow **private networks**. Write down whether it asked. On Linux with a firewall you may have to open UDP 14550 yourself |
| B.2 | Wait | "Copter" shows, and values move. If not, note it and go on with C |
| B.3 | Plan: click four points on the map, **Write**, then **Read** | "Same as on the vehicle" |
| B.4 | Live: set the mode GUIDED, arm, take off to 10 m, land | The app follows. This is the simulator; **never do this step with the drone** |
| B.5 | Settings → Logs → Vehicle Logs: download the flight and open it | Plots and track show |
| B.6 | Stop the simulator with Ctrl-C | "Link lost" within about 3 s, values grey |

Then disconnect in the app.

## C. The drone by USB

**Propellers off. Flight battery unplugged and in another place. Transmitter off.** The USB cable is the only power.

Linux only, once, then log out and in again (Arch: `uucp` instead of `dialout`). Try C.1 **before** this, and write down what the app says without the permission:

```bash
sudo usermod -aG dialout "$USER"
```

| # | Do | Pass when |
|---|---|---|
| C.1 | Plug in the cable. **Connect → Serial** | The port is listed and marked "flight controller". Note its name (`COM5`, `/dev/ttyACM0`) and whether Windows wanted a driver |
| C.2 | Connect at 115200 | Vehicle shown within 10 s: right type and version, **Disarmed** |
| C.3 | Tilt and turn the drone. Then leave the app behind another window for 5 minutes | The horizon follows. Back in front: values are live, no false "Link lost" |
| C.4 | Settings → Parameters: **Download parameters**, then **Save as .param** as `before-tests.param` | The whole list; note the time. The file is where you saved it |
| C.5 | Change `NTF_LED_BRIGHT`, read it again, put it back | Written once, read back right, restored |
| C.6 | Settings → Logs → Vehicle Logs: list, download the smallest one | Opens in the log view |
| C.7 | Pull the cable, wait 10 s, plug it in | "Link lost" within about 3 s; it reconnects by itself within about 15 s of plugging in, also if Windows gives the port another number. If not: does Connect by hand work? |
| C.8 | Pull the cable during **Download parameters**, plug it in, try again | A clear error, then the whole list |
| C.9 | Reboot the drone from the app | Asks first; comes back without a click |
| C.10 | Let the computer sleep for a minute while connected, wake it | It reconnects, or says clearly that the link is gone |
| C.11 | Disconnect in the app, open the port in another program (such as Mission Planner), then connect in the app | A clear message that the port is in use |
| C.12 | Settings → Firmware: choose your board and its right firmware, **Download and check**, then **Test run**. **Never press Flash…** | It passes, and the drone starts again with its old firmware. This finds the board again in its bootloader, which differs on every system |
| C.13 | Download the parameters, **Compare file** with `before-tests.param` | Only the [normal differences](DRONE_TESTING.md#before-you-start) |

C.5, C.9 and C.12 write a setting or restart the drone, so they need a go from the person responsible for it.

## D. Motors

Only when C has passed, and with a go for each step. These stops depend on how the system treats a window, so they must be seen on every system.

**Propellers off and put away. The drone strapped down, a hand near the battery plug, USB as the only link.** Go through [Before every battery plug-in](DRONE_TESTING.md#safety-rules) first. If a motor doesn't stop: **pull the battery.**

| # | Do | Pass when |
|---|---|---|
| D.1 | Motor test: M1 at 5 %, up in small steps until it turns, 10 % at most. Slider to 0. Again, with **Stop** | It stops within about 1 s both times |
| D.2 | While M1 turns, one after another: **minimise** the window; click into another program's window; lock the screen | Stops within 2 s each time, stays off when the window is back, and the page says why |
| D.3 | While M1 turns: leave the page | Stops within 2 s |
| D.4 | While M1 turns: pull the USB cable | Stops within 2 s, and doesn't start again when the cable is back |
| D.5 | While M1 turns: close the app | Stops within 2 s |

Unplug the battery first, then the USB cable.

## At the end

| # | Do | Pass when |
|---|---|---|
| E.1 | Uninstall. Windows: Settings → Apps. Linux: `sudo apt remove drone-sail-gcs`, and delete the AppImage | The app is gone; your recordings in `Documents/DroneSail GCS` are still there |

**Not in this list:** arming the drone and really flashing it. Until somebody does that on Windows or Linux, [What was tested](user/tested.md) says so.
