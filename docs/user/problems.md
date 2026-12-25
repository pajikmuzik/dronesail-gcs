# Problems

## Connecting

**No serial port shows up.** Try another USB cable: many only charge. Press the refresh button beside the port. On Linux, check the [permission for serial ports](install.md#what-the-computer-needs).

**The port can't be opened.** Another program is using it. Close Mission Planner, QGroundControl or a serial monitor.

**"Waiting for heartbeat" doesn't end.** The port is open, but no vehicle is heard. Check that

- the vehicle has power;
- the baud rate is right (57600 for most radios, 115200 for USB);
- it is the port of the vehicle and not of another device;
- the serial port on the vehicle is set to MAVLink.

**UDP: nothing arrives.** The computer's firewall may block the app, or the vehicle sends to another address or port. On macOS, with the firewall on, a window asks whether the app may accept incoming network connections. Nothing arrives until you click **Allow**, and the window may be hidden behind others. If you clicked Deny, change it in System Settings → Network → Firewall → Options.

**Values are often grey.** The link is weak or slow. Switch on **Low-bandwidth link** when you connect, or move the antenna.

**"Another ground station uses system id 255."** Two programs look the same to the vehicle. Change the number of one of them; here it is in **Settings → Preferences → General**. The vehicle's own parameter for its ground station must match, because the ground station failsafe looks at it.

## Simulator

**"No SITL build found."** Build it as described in [Connect](connect.md#simulator), or set its folder in **Settings → Connection and links**.

## Arming

**The vehicle doesn't arm.** Open **Settings → Sensors → Health**. The reasons are listed there; **Check now** asks for them again. Common ones are a missing GPS fix, a compass or accelerometer that isn't calibrated, and a radio that isn't connected.

**Force arm** skips these checks. Don't use it to get rid of a message you don't understand.

## QuickTune

**The step says "Not on this drone".** The firmware has no scripting, or the drone can't hold its position. The step names other ways to tune.

**The drone doesn't arm after the script was installed.** The script may need more memory than the flight controller gives it. Raise `SCR_HEAP_SIZE` in **Parameters** and restart, or delete `VTOL-quicktune.lua` under **Settings → Tools → Files** and restart.

**The new gains are gone.** They were not saved before the landing. The drone puts the old ones back when it lands or disarms.

**The next tune doesn't start.** Move the switch to Low first. The drone must be flying.

## Map

**The map is empty or grey.** There is no internet, or this place wasn't looked at before. Choose the layer **Offline map**, and [download the place](fly.md#maps-without-internet) next time.

**"The map couldn't start."** The graphics driver doesn't offer WebGL. Update it, then start the app again. Everything except the map works without it.

**An area can't be downloaded.** Zoom in if it is too large. If the publisher can't be reached, try later, or enter the address of your own PMTiles file under **Download from**.

## The app

**Linux with an NVIDIA card: "Restart DroneSail GCS soon", or the window stands still.** Some NVIDIA drivers use up the files that a program may open, a few with every picture. The app raises the limit, which lasts for hours, and tells you before it is reached. Land first, then restart the app. A newer driver may not have this fault. If the window still freezes, start the app like this; the map then moves less smoothly:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 dronesail-gcs
```

**Settings are gone.** If the settings file was damaged, the app starts with defaults and keeps the old file as `settings.json.corrupt` beside the new one.

**Something else is wrong.** Use **Report a bug** at the bottom of the list in Settings. It opens the project's page for bug reports on GitHub; the app itself sends nothing.

Reports are public. The app's log helps to find faults, but it can name places you flew to, folders and network addresses. Logs from versions before the first release can also contain the key of your own map source. Telemetry recordings and vehicle logs contain positions. Look through a file before you attach it.

**Open log folder** in the same dialog leads to the log files:

| System | Folder |
|---|---|
| macOS | `~/Library/Logs/io.github.pajikmuzik.dronesail/` |
| Windows | `%LOCALAPPDATA%\io.github.pajikmuzik.dronesail\logs\` |
| Linux | `~/.local/share/io.github.pajikmuzik.dronesail/logs/` |
