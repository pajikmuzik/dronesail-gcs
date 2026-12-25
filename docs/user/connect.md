# Connect

Press **Connect** in the middle of the bar at the bottom (or the key **C**). Choose how the vehicle is connected, fill in the fields and press **Connect**. **Save** keeps a connection for one-click reuse.

![The Connections window with the tabs Serial, UDP, TCP and SITL](images/connect.webp)

When the vehicle is heard, the button shows its type, flight mode and link quality.

## USB

1. **Take the propellers off.**
2. Connect the flight controller with a USB cable that carries data (some only charge).
3. Choose **Serial** and the port marked "flight controller". 115200 baud is right for USB.

## Telemetry radio

1. Plug the ground radio into the computer and power the vehicle.
2. Choose **Serial** and the port of the radio. SiK and RFD900 radios usually use 57600 baud.
3. For a slow radio (ELRS and similar) switch on **Low-bandwidth link**. The app then asks for less data.

## Network

For WiFi telemetry or a companion computer. The computer must be in the same network as the vehicle.

- **UDP, Listen** waits for the vehicle to send. 14550 is the usual port.
- **UDP, Connect to host** sends first, for a device that waits for the ground station.
- **TCP** connects to a host and port.

## Simulator

ArduPilot's simulator (SITL) flies a virtual vehicle on your computer. It is the best way to learn the app: nothing can break. It is part of ArduPilot and **doesn't come with this app**. You build it once from ArduPilot's source code.

1. Get ArduPilot into the folder `ardupilot` in your home folder:

   ```bash
   git clone --recurse-submodules https://github.com/ArduPilot/ardupilot.git ~/ardupilot
   ```

2. Set up the build tools as in [ArduPilot's guide](https://ardupilot.org/dev/docs/building-the-code.html).
3. Build the simulator. Use `plane` or `rover` instead of `copter` for another vehicle:

   ```bash
   cd ~/ardupilot && ./waf configure --board sitl && ./waf copter
   ```

   On a Mac with Xcode 16 or newer, linking can stop with "pointer not aligned". Then use this instead:

   ```bash
   cd ~/ardupilot && LDFLAGS="-Wl,-no_fixup_chains" ./waf configure --board sitl && ./waf copter
   ```

4. In the app: **Connect → SITL → Start new**, choose the vehicle and press **Start SITL**. Give GPS and the position estimate about half a minute.

If ArduPilot is in another folder, set it in **Settings → Connection and links → Simulator (SITL)**. Disconnecting stops a simulator that the app started. To use one that already runs, choose **Running**.

ArduPilot's build tools work on Linux and macOS. On Windows, build and run the simulator in WSL, then connect to it with **Running** or over UDP.

## More than one link, and other programs

**Settings → Connection and links** can keep several links to the same vehicle, for example a radio and WiFi as a backup. Commands go out on the link that heard the vehicle last. The stop of a motor test goes out on every open link.

**Forwarding** sends all traffic to another program, such as Mission Planner, and passes its answers back. That program can then command the vehicle too.

Every session is recorded as a `.tlog` file. You can turn that off on the same page.
