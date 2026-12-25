# First setup of a new multicopter

**Settings → First setup** leads you through a new ArduPilot multicopter, from the frame to a basic tune. It is for quads, hexes, octos, tricopters and other multicopters. Planes, rovers, boats and helicopters get only a note.

> **Take the propellers off** and leave them off until the first hover in step 9.

![The overview: ten steps, each with its state](images/first-setup.webp)

## How it works

You can open the steps in any order. Each one shows what the app checks and what it found:

| State | Meaning |
|---|---|
| **Done** | The drone's own values show it, or you confirmed it. |
| **Your check** | Only you can judge it, for example which motor turned. Look, then press **Confirm**. |
| **To do** | It is still missing. |
| **Needs attention** | Something is set in a way that can cause trouble. The text says what. |
| **Not on this drone** | The drone or its firmware doesn't have it. |
| **Unknown** | The drone isn't connected, or its values are not read yet. |

- "Done" is worked out from the drone each time. It isn't remembered from another day or another drone.
- What you confirm counts only while the drone keeps the values it had then. Change them, and the app asks again. It can't notice work with a screwdriver: after you swap wires or motors, check the motors again.
- Where several values belong together, you see the old and the new ones first. Untick what you don't want, then press **Write**. This works only while the drone is disarmed.

**Before you start,** save the parameters on the **Overview** page. With that file you can go back.

## The steps

1. **Frame:** the shape, the motor layout and how the flight controller is mounted.
2. **Accelerometer:** calibration in six positions, then level. The app asks you to check the level even if one is stored, because the stored one may be from before you turned the flight controller.
3. **Receiver:** choose your receiver, and the app offers the values for its port. Then calibrate the sticks.
4. **Modes and switches:** flight modes, a switch that arms, and one that stops all motors at once, **also in the air**. Press **Find** and move the switch. One switch can do both: then low stops the motors and high arms.
5. **Motors and ESCs:** the type of your ESCs, then the motor test and the guided mapping. For PWM and OneShot ESCs the page explains ArduPilot's calibration; the app never starts it. DShot needs none.
6. **Battery and start values:** the battery monitor, then starting values from the propeller size and the battery.
7. **Failsafes:** what the drone does when it loses the radio, the app or its position, or when the battery is low. The guide offers **Land** for all of them, because that suits a first flight. Land comes down where the drone is, so fly over open ground. Look at them again after the first flights. If an option (`FS_OPTIONS`) makes the drone fly on in some modes, the step names them. Clear it with the `FS_OPTIONS` row in the review, which starts unticked, or confirm that you want it.
8. **Compass and GPS.**
9. **Ready to fly:** what the drone still complains about, and the first hover.
10. **QuickTune:** see below. It is optional.

## QuickTune

QuickTune is a script by ArduPilot that finds better gains for roll, pitch and yaw while the drone hovers. The app downloads it, puts it on the drone and shows how the tune goes. **You** start, stop and save the tune with a switch on the transmitter.

> **We have tried QuickTune only in ArduPilot's simulator, never on a real drone.** A tune makes the drone shake on purpose, and wrong gains can crash it. Be ready to move the switch to Low.

### What it needs

- ArduPilot 4.5 or newer with scripting. Flight controllers with 1 MB of memory or less usually don't have it; the step then says **Not on this drone** and names other ways to tune.
- A memory card in the flight controller, if it stores its files there.
- A drone that hovers well in **Loiter**. That needs a GPS and a compass, or another source of position and heading.
- Internet for the download. Without it, copy the script yourself: **Settings → Tools → Files**.

### Set it up

1. Press **Download and set up**. The app says first what it will do and where the script comes from. The flight controller may restart on the way.
2. Choose the switch: press **Find** and move it.
3. **Look which way is which.** The page shows live what each position does on your radio:

| Switch | A switch with three positions | A switch with two positions |
|---|---|---|
| **Low** | Puts the old gains back | Puts the old gains back |
| **Middle** | Tunes | – |
| **High** | Saves | Tunes, and saves by itself after the end |

"Low" is what the drone receives, not where the switch points. On some radios it is the upper position.

### Fly it

In an open place without people, in light wind and with a full battery:

1. Take off with the switch on **Low**, climb to about 10 m and let the drone stand still in Loiter.
2. Move the switch to the position that tunes. Leave the sticks alone: moving roll, pitch or yaw pauses the tune.
3. Watch the **QuickTune** panel at the bottom right of **Live**.
4. If the drone shakes hard, move the switch to **Low**. The old gains come back at once.
5. When the panel says **Done, not saved**, save **before you land**. With three positions, move the switch to **High**. With two, leave it where it is: the drone saves by itself after the time in `QUIK_AUTO_SAVE`. Land only when the panel says **Saved**. If you land or disarm first, the old gains come back.
6. After landing, put the switch to **Low** and open the QuickTune step again. It reads the gains from the drone and shows them beside the ones from before. For that the app must have been connected, with the parameters read, when the tune began; otherwise it shows only the new ones. After several tunes in a row it shows the gains from before the first.
7. Make a short, careful hover before you fly on.

### The panel in Live

It appears while QuickTune is on. It only shows; it has no buttons.

| It says | Meaning |
|---|---|
| **Ready** | The script runs. |
| **Not started** | The switch asked for a tune, but the drone wasn't flying. |
| **Tuning**, with the axis | It is working. |
| **Done, not saved** | All axes are finished. Save now, or keep flying until it saves by itself. |
| **Saved** | The new gains stay. |
| **Put back** | The drone has its old gains. |
| **Stopped** | The drone didn't hold its attitude, so the script gave up and put the old gains back. Scripts for ArduPilot 4.5 don't do this. |
| **Script error** | The new gains may still be active. Land. A restart brings back the saved ones. |
| **Not confirmed** | The drone landed, and the app didn't hear whether the gains were saved. Compare them in the QuickTune step. |

**The panel shows the last thing the drone said**, with its age beside it. The script says nothing between its messages, and a radio can lose some. For another tune after **Put back** or **Stopped**, move the switch to Low first.

If the app was started after the drone, the panel may appear only when the drone says something, or after the parameters are read: open **Settings → First setup** once.

## How it was tested

- **The values the guide writes** were written and read back in the simulator, and its checks were tested with made-up drones. The failsafes were tried there in flight: without the radio, a position or the app, and with a low battery, the drone landed. We haven't gone through the whole guide with a real drone yet.
- **QuickTune** was flown only in the simulator, with the scripts of 4.5.7, 4.6.3 and 4.7.3.
- **CAN and PWM ESCs, tricopters and coaxial frames** were tested in the simulator or with made-up data only.
