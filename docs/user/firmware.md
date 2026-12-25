# Firmware

> **Experimental.** Flashing on real hardware is tested on [one board](tested.md) only. If a flash goes wrong you may need ArduPilot's own recovery steps. Don't try it for the first time on the day you want to fly.

**Settings → Firmware** installs or updates ArduPilot on a flight controller over USB.

## Before

- Take the **propellers off** and unplug the **flight battery**.
- Connect the board by its own USB cable, straight to the computer. Not over a telemetry radio.
- Save the parameters (**Settings → Parameters → Save as .param**). The app also offers this before it flashes.

## Flash

1. **Board:** choose the connected board. For a board that doesn't connect, choose **Wait for a board to be plugged in**.
2. **Firmware:** press **Download the list**, check the board type, choose the vehicle and version, then press **Download and check**. **Stable** is right for nearly everybody. You can also choose an `.apj` file of your own under **From a file**.
3. Press **Test run** first. It does everything up to the erase and writes nothing.
4. Press **Flash…**, read the summary, tick that it is safe, and hold the button.
5. Keep the cable in and the app open until it says that the new firmware is on the board.

Firmware for another board is never written.

## After

- Check the parameters and calibrations before you fly.
- If you changed the vehicle type, for example from Copter to Plane, all parameters are lost. Set the vehicle up again.

## If it goes wrong

A flash that stopped halfway doesn't break the board: its bootloader stays, so you can flash it again. The page **Firmware** shows the steps at the bottom, from the simplest to the last resort.
