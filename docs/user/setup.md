# Set up the vehicle

**Take the propellers off** before you start, and leave them off until the motor test and the radio check are done.

Connect the vehicle, then open **Settings**. Most changes need the vehicle disarmed. A changed value is written to the vehicle at once and read back. While the vehicle is armed the app warns you, and you must hold the button to write. If the vehicle arms just as you change a value, the app normally notices, doesn't write it and asks for the hold. Over a slow radio a change can still get through at that moment, so don't change settings while somebody arms the vehicle.

The value read back is what the vehicle uses now. That doesn't prove it is saved: a drone we tested once lost settings at a restart. Restart the vehicle and check the settings that matter for safety before you fly.

If a change needs a restart, a bar with the reboot button appears.

## A new multicopter, step by step

**Settings → First setup** leads you through all of this and checks it: see [First setup](first-setup.md). The same settings are also on these pages:

1. **Flight Controller → Frame Type.** Choose the shape and the motor layout, write them, then reboot.
2. **Sensors → IMU.** Calibrate the accelerometer: the vehicle must be held still in six positions. Then put it level and press **Set level**.
3. **Sensors → Compass.** Calibrate outdoors, away from metal and cars. Turn the vehicle through all directions until every bar is full, look at the result, then **Save calibration**. Reboot afterwards.
4. **Flight Controller → RC Input.** Calibrate the radio: move every stick and switch to both ends. Check that each stick moves its own channel. Choose the flight modes of the mode switch.
5. **Flight Controller → Motors.** Choose the ESC protocol, then run the motor test (below).
6. **Flight Controller → Other.** Set the battery monitor and all failsafes: battery, radio and ground station. Decide what the vehicle does when it loses each of them. With an ELRS receiver in MAVLink mode, **don't rely on the ground station failsafe**: the vehicle also takes the sticks as a sign of life from the app, so while the transmitter is on it doesn't notice that the app is gone. We saw this on a real drone. The radio failsafe still works when the transmitter is lost.
7. **Flight Controller → PID Tuning.** For a new, untuned multicopter, starting values are worked out from the propeller size and the battery. Untick what you don't want to change.
8. **Sensors → Health.** Everything the vehicle still complains about is listed under **Pre-arm checks**. It arms only when this says **Ready to arm**. **Arming checks** below shows which checks the vehicle runs. Leave them all on for flying. To change them, tick or untick and press **Write** (hold it when the vehicle is armed). **Turn all on** brings back every check. The dot beside each check is green when it passes and red when it stops arming, with the vehicle's reason; grey means turned off or not known yet.

Planes and rovers don't have their own setup pages yet. Use **Parameters** together with [ArduPilot's guides](https://ardupilot.org).

![Health: ready to arm, and a dot beside every arming check](images/health.webp)

## Motor test

> **Remove all propellers first.** The motors really spin, and the test turns off the radio and ground station failsafes while it runs.

Tick that the propellers are removed and switch the test on. Raise a slider to spin that motor, and check its place and direction. **ALL** spins them all. Above 20 % the motors pull hard: hold the frame down and keep clear.

**To stop, press Stop in the app.** The motors also stop when the app is no longer the window in front: minimised, another window active, or the screen locked. The arm switch on the transmitter does nothing during a motor test. If the vehicle no longer hears the app, the motor stops by itself after about 1.5 s. Keep only one link open: with two, the test goes on when one of them is lost. A transmitter switch stops the motors only if its channel is set to motor emergency stop (`RCn_OPTION` 31), and only while the radio works. We tried that on one real drone.

![The motor test: the motors and their direction, a slider for each, and Stop](images/motors.webp)

**Guided mapping** spins one motor after another and asks where it was and which way it turned. It then works out the right outputs. Nothing is written before you press **Write**.

## Parameters

**Settings → Parameters** lists every parameter with ArduPilot's own description.

- **Changed** shows what differs from the default.
- The star keeps a parameter in your own list.
- **Save as .param** makes a backup. Do it before every larger change and before a firmware update.
- **Compare file** shows the differences from such a file, so you can write back what you need.

![The parameter list with groups, values and defaults](images/parameters.webp)

## Other pages

- **Ports:** what each serial port is used for. A wrong setting can cut your own connection.
- **OSD:** drag the items of the on-screen display to their place.
- **EKF, External Vision, Optical Flow, Rangefinder:** for vehicles that have these sensors.
- **Tools → MAVLink Inspector:** every message on your links, for finding faults.
