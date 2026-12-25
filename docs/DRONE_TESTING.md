# Testing on a real drone

A simulator can't show real USB, a slow radio, real motors or a real bootloader. This is the checklist for those tests, **on a bench: nothing here flies.** What it found so far is in [What was tested](user/tested.md).

> **At your own risk.** Motors start without warning when something goes wrong. Read the safety rules first, and don't skip any. If you are unsure, don't do the step.

| Stage | Propellers | Flight battery | Links |
|---|---|---|---|
| 1. Look and connect | on or off | **unplugged** | USB only |
| 2. Radio, motors and failsafes | **off** | plugged in after the calibrations | USB, and UDP over ELRS or your own radio |
| 3. Flashing | **off** | **unplugged** | USB only |

The stages run in this order. A stage starts only when the one before it has passed. If your receiver gets no power from USB, everything that needs the radio is in stage 2. **Never plug in a battery with propellers on to make a radio test possible.**

## For every new feature

1. **Simulator first.** Add a test to `crates/gcs-core/tests/sitl.rs` for whatever talks to the vehicle, and run it. The drone comes only after it passes.
2. **Plan the drone steps** before touching the drone: what is done, what should happen, and what would be a failure. Include a failure on purpose, such as a pulled cable, a lost radio or arming in the middle.
3. **Pick the lowest stage that shows it** (table above). Reading and display: stage 1. Radio, motors, arming, or writing over the radio: stage 2. Firmware: stage 3. A feature that uses the link runs over USB **and** over a radio.
4. **The safety rules below always apply.** The person responsible for the drone does everything physical, and gives a go before each step that arms, spins motors, writes settings, reboots or flashes. That also holds when a script or an AI assistant drives the app. Save the parameters first and compare them at the end.
5. **Write down the result** of every step in the pull request: pass, fail or skipped, with the date, the board, the ArduPilot version and the link. A problem stays open until it is fixed and tried again on the drone.
6. **Bugs get a test** in the simulator or as a unit test, so they can't come back.

What you can't try (another vehicle type, a missing sensor, no drone at all, anything that needs flying) is named in the pull request as "simulator only". That is fine; nobody has to own a drone to contribute.

[`tools/bench`](../tools/bench/README.md) has a test copy of the app that scripts can drive, for rehearsing these steps in the simulator.

## Safety rules

1. **Propellers on means no battery within reach.** Put the battery in another place, not just next to the drone.
2. **Never in stage 1:** arming, force-arm, motor test, guided mapping, calibration, flashing. An armed state or a running test could still be there when a battery is plugged in.
3. **Before stage 2, take all propellers off** and put them away.
4. **In stage 2 the drone is strapped down** and one person keeps a hand near the battery plug. **The battery plug is the real stop.** For the first power-up use a current limiter (smoke stopper) if you have one.
5. **Throttle fully down and arm switch off before every reboot, every USB plug-in and every battery plug-in.** With the throttle up at start, ArduPilot goes into ESC calibration. At the next start with the throttle still up, it passes the stick straight to the motors without arming. If the app shows "ESC calibration", or the drone doesn't come back after a reboot: unplug the battery first, throttle down, pull USB, plug USB in again, and check that `ESC_CALIBRATION` is 0 (or 9, disabled) before the battery goes in.
6. **With ELRS in MAVLink mode the transmitter is not an independent stop.** Sticks, switches and the app share one radio. During a motor test the arm switch does nothing ([ADR 0010](adr/0010-motor-test-hold.md)). Only a switch set to motor emergency stop (`RCn_OPTION` = 31) stops a motor test, and only while the radio works.
7. **One link at a time in stage 2.** Before every motor or arming test, check in Settings → Connection and links that exactly one link is open. With two open, breaking one doesn't stop a motor: the app goes on over the other.
8. Never use force-arm. If the drone refuses to arm, write the reason down; that is the result.
9. Power the transmitter's module only with its antenna on. Handle the battery as usual, never unattended. A video transmitter gets hot without airflow: unplug it, set it to its lowest power or point a fan at it.

**Before every battery plug-in**, look at the app over USB: it says **Disarmed**, no motor test or calibration is open, there is no "ESC calibration" message, and the drone was rebooted after the last calibration. Propellers off, transmitter on, throttle down, arm switch off. Only then plug in, hands clear of the motors. **Plugging in the battery does not restart a board that already runs from USB.**

**Stop at once and unplug the battery** if:

- a motor turns that nobody started, whatever the app shows;
- a motor runs on more than 2 s after Stop;
- the app still shows "disarmed" more than 3 s after you armed or started a motor yourself (up to about 1 s is normal: the drone reports it once a second);
- something smells, smokes or gets hot.

Don't repeat the step. Save the logs first.

## Before you start

**Write down** the board, the ArduPilot version with its commit (start-up messages), the frame, ESC protocol, battery cells, GPS and compass, the receiver and its serial port.

**Backup, by USB, with no battery,** before changing anything:

- **Settings → Parameters → Save as .param**, named `before-tests.param`. Keep a copy outside the computer.
- Settings → Connection and links: telemetry recording is on.

**Comparing parameters:** always press **Download parameters** first, then **Compare file**. The drone changes some values by itself, so these differences are normal: `STAT_*`, `BARO*_GND_PRESS`, `INS_GYR*OFFS_*`, `INS_GYR*_CALTEMP`, and `COMPASS_DEC` after a GPS fix. Write down every other name. Look at "only in the file" too. Parameters that are only on the drone aren't shown.

## Stage 1: no battery, USB only

Nothing here moves a motor. The USB cable is the drone's only power, so pulling it restarts the board. The transmitter stays off.

| # | Do | Pass when |
|---|---|---|
| 1.1 | Connect by USB, 115200 | Vehicle shown within 10 s, right type, version and mode |
| 1.2 | Live view, 5 minutes; then 5 minutes with the window hidden | Values keep updating; no false grey values or "Link lost" |
| 1.3 | Tilt and turn the drone by hand | Horizon follows, right way round (nose down, right side down). Heading follows if there is a compass |
| 1.4 | Battery, GPS and RC with nothing connected | None is shown as a good value; unknown is "—". A green dot on the battery tile at about 0 V is a fail |
| 1.5 | Sensors → Health | The pre-arm reasons match what is really missing |
| 1.6 | Every page under Flight Controller and Sensors | Opens without an error; values fit the drone. What the firmware lacks says so. **Look only** |
| 1.7 | Settings → Parameters: download, compare with `before-tests.param` | The whole list loads (note the time); only the normal differences |
| 1.8 | Change `NTF_LED_BRIGHT`, read it again, put it back | Written once, read back right, restored |
| 1.9 | Plan: **Read** the drone's Mission, Fence and Rally, save them as a **.plan with all lists**. Write a 5-point mission and read it back. Clear, **Write** the empty list, read again. The same with a small fence and one rally point. Last, open the saved file and write all three lists back | Read back equal each time; 0 items after the empty write; at the end the drone has its own lists again |
| 1.10 | Vehicle Logs: list; download the smallest one | Opens in the log view |
| 1.11 | Tools → Files: list the card | Folders shown; nothing changed |
| 1.12 | In the Live view: pull the cable, wait 10 s, plug it in | "Link lost" within about 3 s, values grey; reconnects by itself after the board has started |
| 1.13 | Pull the cable during the parameter download | A clear error; a second try works. By USB the list may load too fast to interrupt |
| 1.14 | Reboot the drone from the app | Asks first; comes back; telemetry goes on without a click |

## Stage 2: propellers off

### 2A. Calibration, by USB, battery still unplugged

| # | Do | Pass when |
|---|---|---|
| 2.1 | Accelerometer calibration, all six poses | Each pose is recognised; ends with success; reboot offered |
| 2.2 | Set level | Asks first; the horizon is level afterwards |
| 2.3 | Only with an external compass: start its calibration, turn, then **Stop** (**Discard** if it has already finished) | Progress moves; the old offsets are still there; the page says the drone won't arm before a reboot |
| 2.4 | **Reboot the drone from the app**, throttle down | It comes back; Health shows no "calibrated requires reboot" |

2.4 is not optional: after a started calibration ArduPilot refuses to arm until a reboot, even if the result was thrown away. With all arming checks off it doesn't refuse, so the reboot is up to you.

### 2B. First power and the sticks, by USB

Strap the drone down, go through "Before every battery plug-in", then plug in.

| # | Do | Pass when |
|---|---|---|
| 2.5 | Battery values | Voltage within 0.2 V of a multimeter; current near 0 to 1 A. The percentage is counted from `BATT_CAPACITY` at power-on, so a part-used battery also starts near 100 % |
| 2.6 | RC Input: move every stick and switch **except the arm switch** and any switch that saves trim. Move yaw only briefly: held right with the throttle down, it arms the drone after 3 s. If the sticks only arrive over MAVLink, do it after 2C | Each one moves its own channel; the app shows **Disarmed** the whole time. If not, disarm at once and note it. Don't calibrate |
| 2.7 | Ready to arm: STABILIZE, throttle down, motor stop switch off, no circle or polygon fence on, `ARMING_NEED_LOC` 0, Super Simple off. Note every value you change | Health shows nothing that blocks STABILIZE. A missing GPS fix alone doesn't |

### 2C. Only for ELRS: set it up for MAVLink

Skip this with another radio. It changes how the sticks reach the drone. Note every old value; at the end you can go back. ELRS needs at least 3.5.0 on the module and the receiver, and 1.5.0 on the backpack.

1. **Never change `SERIAL0_*`: that is USB, the way back in.** Find the receiver's port, `SERIALn` below. It needs both wires, TX and RX.
2. Check, or the sticks are ignored: the drone's ID `SYSID_THISMAV` is 1 and its ground station ID `SYSID_MYGCS` is 255 (called `MAV_SYSID` and `MAV_GCS_SYSID` from 4.7); `RC_OVERRIDE_TIME` is above 0; `RC_OPTIONS` has bit 1 and bit 14 off. The app's own ID (Settings → Preferences) is normally 255.
3. Set `SERIALn_PROTOCOL` = 2, `SERIALn_BAUD` = 460 and `RSSI_TYPE` = 5. ArduPilot's page says baud 115, but ELRS fixes its side at 460800. Leave the stream rate parameters alone: the app asks for its own rates.
4. ELRS 3.x: with the receiver connected, set its serial protocol to MAVLink (Lua → Other Devices). ELRS 4.x does it by itself.
5. Unplug the battery. With the receiver off, set the module's **Link Mode** to MAVLink. Start with **333 Hz Full** (2.4 GHz). Note the old switch mode: it changes to Hybrid or 16ch/2.
6. ELRS Lua → Backpack → **Telemetry: WiFi**. Don't use "Enable Backpack WiFi": that is its update mode.
7. Throttle down, pull USB and plug it in again so the board restarts. **Connect by USB first** and read the values again. If USB no longer works, stop here. Then go through "Before every battery plug-in" and plug in.
8. Settings → Preferences → Map → **Download an area** for the test place, while there is still internet. Then join the backpack's WiFi, `ExpressLRS TX Backpack …`. The computer has no internet on it.
9. App: **UDP → Listen**, port **14550**, **Low-bandwidth link** on. On macOS, allow incoming connections if it asks. If nothing comes: **Connect to host**, `10.0.0.1`, port `14555`.

### 2D. Look and connect by radio

"UDP" below is the ELRS WiFi; with another radio, use its link. Disconnect the USB link in the app, unless the step says otherwise. The cable can stay in. No motor turns here.

| # | Do | Pass when |
|---|---|---|
| 2.8 | Repeat 1.1, 1.2, 1.3, 1.7 and 1.8 | As in stage 1; the ELRS values also differ. Note the time of the parameter download |
| 2.9 | Repeat 1.9 (mission, fence, rally). Vehicle Logs: list, start a download, cancel. Files: list | As in stage 1; the cancel works; the drone's own lists are back |
| 2.10 | RC Input, every stick and every flight mode position, **except the arm switch** | Channels move. If the page is empty, look at `RC_CHANNELS` in Tools → MAVLink Inspector |
| 2.11 | Leave the backpack's WiFi for 20 s, join again | "Link lost", grey values, then back without a click in the app |
| 2.12 | Switch the transmitter off for 20 s, then on; join its WiFi again | The same. Then once more watched by USB: a radio failsafe message. Write down whether the screen says the radio is gone |
| 2.13 | USB and UDP both open, then pull the USB cable; plug it in again | One vehicle, not two; it goes on by UDP; the USB card says "Reconnecting" and comes back |
| 2.14 | Reboot the drone from the app, throttle down | Asks first; comes back; telemetry goes on without a click |
| 2.15 | 250 Hz; then 333 Hz with Low-bandwidth **off** | Note what goes grey. **Afterwards back to 333 Hz Full with Low-bandwidth on**; everything below runs like that |
| 2.16 | Layer **Offline map**, zoom to street level; then the normal layer in a part not viewed before | Streets show; the offline map fills in |
| 2.17 | Firmware page with UDP only, start nothing | The radio isn't offered as a board to flash. The board's own USB port may be listed while the cable is in |

### 2E. Motors

Run every step once by USB and once by radio, with **only that link open** (rule 7). Keep the app's window in front: anything else stops the motor on purpose ([ADR 0033](adr/0033-motors-stop-when-not-in-front.md)). Film 2.19 and 2.21 to 2.23 with a phone; the time to the stop is measured on the film.

| # | Do | Pass when |
|---|---|---|
| 2.18 | Motor test page before the two unlocks; then M1 at 5 %, up in small steps until it turns, 10 % at most. Then M2 to M4 | No slider moves before the unlocks. Right motor, right place, right direction |
| 2.19 | Slider to 0, and the Stop button | Motor stops within about 1 s |
| 2.20 | ALL at the lowest turning value | All start within about 1 s, Stop stops all |
| 2.21 | Leave the page while a motor turns; the same by hiding the window | Stops within 2 s both times |
| 2.22 | **Break the link while a motor turns.** USB: pull the cable. UDP: leave the WiFi | **Stops within 2 s and does not start again** when the link is back |
| 2.23 | **Switch the transmitter off while a motor turns** | Stops within 2 s of the transmitter going dark; does not start again when it is back |
| 2.24 | If a switch is free: set its `RCn_OPTION` to 31, switch off first. Flip it while a motor turns | The motor stops at once and doesn't start when the switch goes back |
| 2.25 | Hold one motor for 60 s at the lowest turning value | Runs evenly, no stop by itself |
| 2.26 | Guided mapping, one full round. **Press Write only if it is right and needed** | Finds the real layout |

If you pressed Write: do what the app says. If it asks for a reboot, reboot with the throttle down, unplug the battery for 10 s, and go through "Before every battery plug-in". Then run guided mapping and 2.18 again. Go on only when every motor is right.

### 2F. Arming

In STABILIZE, throttle at zero; motors turn at idle. The drone disarms itself after about 10 s (`DISARM_DELAY`). **If it does so before a check is finished, the check doesn't count: arm again and repeat it.** Settings pages show no Disarm or E-stop, so there you disarm with the transmitter.

| # | Do | Pass when |
|---|---|---|
| 2.27 | Arm from the app, then Disarm | Asks first; state is right within 2 s. A refusal shows ArduPilot's reason |
| 2.28 | Arm, wait | The drone disarms itself and the app shows it |
| 2.29 | Arm, then **E-stop** at once: hold the button until it is sent | Motors stop at once, well before 10 s; the app shows disarmed |
| 2.30 | Arm with the transmitter, disarm with the transmitter | The app follows both |
| 2.31 | One page per arming: open it, arm with the transmitter, look, disarm with the transmitter. Motors, IMU, Compass, Firmware (Firmware by USB). **Press nothing there** | Motor test and calibrations are locked; Firmware says the vehicle is armed |
| 2.32 | Open `NTF_LED_BRIGHT` first. Arm with the transmitter, change it and hold to write. Disarm, then put it back | Warns and wants the hold while armed |
| 2.33 | Only if 2.24 ran: armed at idle, flip the emergency stop switch. **Disarm and check it before you move the switch back**: the drone stays armed, and the motors would turn again | Motors stop at once |

### 2G. Failsafes

Write down the present values first. Throttle at zero.

| # | Do | Pass when |
|---|---|---|
| 2.34 | `FS_THR_ENABLE` must not be 0; if it is, set 1. By USB only: arm from the app with the arm switch off, then switch the transmitter off within 3 s. **Before it goes on again: throttle down, arm switch off** | "Radio Failsafe - Disarming" about 1 to 2 s after the radio is gone, and the motors stop. A disarm at 10 s without that message is a **fail** |
| 2.35 | **Pilot keeps control.** `DISARM_DELAY` = 30, UDP only. Arm, leave the WiFi, disarm with the transmitter. Again, but quit the app instead. Then put `DISARM_DELAY` back | The motors stop as soon as the transmitter disarms, both times |
| 2.36 | **Stay disarmed.** `FS_GCS_ENABLE` = 1, `LOG_DISARMED` = 1 (download no logs over the radio meanwhile; the app refuses). UDP only: quit the app for 20 s with the transmitter on. Start it again and read the drone's log | **No "GCS Failsafe" is expected**: the receiver sends the sticks as system 255, which ArduPilot takes for the ground station |
| 2.37 | The same with the transmitter also off | "GCS Failsafe" in the log about 5 s after both are gone. Without this, 2.36 proves nothing |
| 2.38 | Put every value back; compare with `before-tests.param` | Only the normal differences, the calibration and the ELRS setup. A compass calibration also sets `COMPASS_LEARN` to 0 |

**Gate to stage 3:** 2.18, 2.19, 2.21, 2.22, 2.27, 2.29 and 2.31 pass on both links, 2.23, 2.34 and 2.35 pass. The battery is unplugged and put away.

## Stage 3: flashing

**Flashing can leave a board without firmware and can erase its settings.** Do it only on a spare drone, or one you are ready to set up again.

**USB only, propellers off, battery unplugged.** The download needs internet, so leave the backpack's WiFi. Straight cable, no hub, laptop on its charger, other ground stations closed. A development build can't be brought back from ArduPilot's list, unless you still have its `.apj` file.

**Ready first, or 3.5 doesn't start:**

- `before-flash.param` saved with this app, with a copy outside the computer.
- Recovery files on the computer, `arducopter_with_bl.hex` for exactly this board, from [firmware.ardupilot.org](https://firmware.ardupilot.org): the version to be flashed, and the one closest to what is on the board now.
- **DFU tried once without writing.** Hold the board's button, plug in USB, open STM32CubeProgrammer, choose USB: the board is listed and Connect works. **Don't press Erase, Download or Read Unprotect.** Disconnect, plug in again without the button: the old firmware starts.

| # | Do | Pass when |
|---|---|---|
| 3.1 | Pick a board with a **different board number** and download it. **Don't press Flash…, whatever the page shows** | "This board can't be flashed now" names both boards; Test run and Flash… are greyed out. If not, stop: that is a finding |
| 3.2 | Pick the right board, Copter (not the helicopter build), the newest stable version; download | "Checked and ready"; "Firmware is for" that board |
| 3.3 | **Test run** | Passes; the old firmware starts again; parameters unchanged |
| 3.4 | Test run with "Wait for a board to be plugged in": press **Stop** when it asks for the replug, then OK. Start it again and replug | First "Stopped. Nothing was changed."; then it finds the board and passes |
| 3.5 | The bootloader's own check: the firmware from 3.1, "Wait for a board to be plugged in", **Test run only, never Flash…** | The test run doesn't pass and says the firmware is for another board; nothing was changed; the old firmware starts |
| 3.6 | Pick the file from 3.2 again and check "Firmware is for". **Flash it** | Offers the backup; ends with "The new firmware is on the board"; connects with the new version |
| 3.7 | Compare with `before-flash.param`; Health | Differences are expected here: a new version renames and converts some parameters. Go through each one. `INS_ACC*`, compass offsets, motor outputs (`SERVO*`, `MOT_*`), failsafes and the receiver's `SERIALn_*` still mean the same. Save `after-flash.param` |
| 3.8 | **Flash the same version again.** While it writes, try once to quit the app and once to close its window. Don't use Quit in the Dock, Force Quit, log out, or touch the terminal if the app runs from it | The app stays open and goes on; it finishes. Compared with `after-flash.param`: only the normal differences |
| 3.9 | Flash an **older stable version**, connect, then flash the new one again | The older version gets a warning; both start. Back on the new one: only the normal differences to `after-flash.param`; restore any other before 3.10 |
| 3.10 | **Pull the cable at about half of the writing.** Wait 5 s, read the message, press OK, choose "Wait for a board to be plugged in", check that the file is still "Checked and ready", flash, plug in when asked. Connect by hand | "The board has no working firmware now"; the second flash repairs it; compared as in 3.8. If it says the board didn't confirm its start, the pull came too late: replug and note it |

3.6 starts only when 3.1 to 3.5 passed, and it needs a go at that moment. So does 3.10, the last flashing test.

**Before the battery goes in again:** the comparison with `after-flash.param` is clean, and `ESC_CALIBRATION` is 0 or 9. Then repeat 1.1, 1.3, 2.6 or 2.10, 2.18, 2.19, 2.22 and 2.29 on the new version, **with the propellers off throughout**.

### If a flash fails

1. Don't quit the app. Photograph the message and copy the app's log. The bootloader stays on the board, so there is no hurry. Propellers off, battery out.
2. Press OK, then follow the steps at the bottom of the Firmware page from the top. The first one asks you to unplug the board; that is right.
3. Only if the board doesn't appear after two tries with another cable and port: DFU with STM32CubeProgrammer and the recovery file. **On many boards that erases all parameters and calibrations.** Don't choose a full chip erase unless the normal write fails.
4. After DFU treat the drone as not set up. Load the parameter file that belongs to the firmware on the board and write it, reboot, do it again (some parameters appear only after a reboot), reboot, and compare. No battery until that is clean.

## First setup guide

Steps marked **go** need a go from the person responsible for the drone. **Propellers off for the whole round.** The hover (step 9 of the guide) and QuickTune (step 10) are simulator only. Save the parameters first.

### Look only, by USB, battery unplugged, transmitter off

| # | Do | Pass when |
|---|---|---|
| G.1 | Open the overview and all ten steps | Every step opens, and its state fits the drone. **A "Done" that isn't true is a fail** |
| G.2 | Compare steps 1, 5, 6 and 8 with what is fitted: frame, ESC protocol, battery cells, GPS and compass | The same as on the drone |
| G.3 | Open step 10 | On firmware without scripting: "Not on this drone", with the reason, and no download button |
| G.4 | Look at step 3 with the transmitter off | No "Done" for the radio input |
| G.5 | Confirm the frame. Close the app, open it, connect again | Still confirmed |
| G.6 | Pull the cable while step 7 is open, wait 10 s, plug it in | "Unknown" while it is away **and until the parameters are read again**; then the same states as before |

### Write, by USB, battery unplugged

| # | Do | Pass when |
|---|---|---|
| G.7 | Turn `AHRS_ORIENTATION` to another value in Parameters, then back. **go** | Orientation and level ask again while it is changed; the old confirmation counts again afterwards |
| G.8 | Step 7: open the review, untick one row, **Write**. **go** | Only the ticked rows are written; each is read back; the unticked one is unchanged |
| G.9 | Step 7: change two values first so that there is something to write. Press **Write** and pull the cable at once. **go** | A clear error, no "Done"; after the cable is back, the page shows what was really written. If USB is too fast to interrupt, write that down; G.15 does it over the radio |
| G.10 | Step 3 again with ELRS: open the review for the receiver's port, **do not write** | It proposes what is already set: MAVLink at 460 |
| G.11 | Reboot from the app, throttle down. **go** | Every value written above is still there |
| G.21 | Sensors → Health → **Arming checks**: press **Turn all on**, **Write**. Then **Check now**. Then put it back, or keep it on. **go** | `ARMING_SKIPCHK` (from 4.7) reads back 0, and the page gives the real reasons. Each reason turns the dot of its check red; no dot is green while the page says otherwise. The drone is not armed in this step |

After G.8 and again after G.11, compare all parameters with the saved file.

### Radio and motors, battery plugged in

Follow "Before every battery plug-in". The drone is strapped down, one hand near the battery plug. **Only one link open.** G.13 to G.15 run over the radio. Don't turn arming checks off or force-arm to get past a refusal.

| # | Do | Pass when |
|---|---|---|
| G.12 | Battery in, transmitter on. Step 3 and 4 by USB: move the sticks; press **Find** and move a switch. **With the arming checks on the drone can now arm: arm switch off, and raise the throttle before moving yaw** (throttle down with yaw right arms it). **go** for the battery | Live channels; **Find** names the switch that moved, not another one |
| G.13 | Step 4: put Motor Emergency Stop (`RCn_OPTION` 31) on a free switch, **switch at Low first**. **go** | Written after the review; the step says on which channel |
| G.14 | Step 5: one motor at the lowest value that turns it, then flip the stop switch; then the same by USB (this is 2.24). **go** | The motor stops at once, and does not start again when the switch goes back |
| G.15 | Step 7 over UDP: change two values, press **Write**, and switch the transmitter off at once. **Before it goes on again: throttle down, arm switch off.** **go** | A clear error; after the radio is back, the page shows what was really written |
| G.16 | Arm with the transmitter while the review of step 7 is open, then press **Write**. Disarm with the transmitter. **go** | Nothing is written while armed; the page says why |
| G.17 | Armed at idle, flip the stop switch. **Disarm and check it before the switch goes back**, because the drone stays armed and the motors would turn again (this is 2.33). **go** | The motors stop at once |
| G.18 | By USB, with the values of step 7 written: arm from the app, then switch the transmitter off within 3 s. **Before it goes on again: throttle down, arm switch off.** **go** | "Radio Failsafe - Disarming" within about 2 s: on the ground it disarms, it can't land |

### After

| # | Do | Pass when |
|---|---|---|
| G.19 | Battery out. By USB: load the saved parameters and write back what differs. If the file has the arming checks off, consider keeping them on. **go** | Each value read back right |
| G.20 | Reboot, **Download parameters**, compare with the file. **go** | Only the normal differences ("Comparing parameters") |

**Fail and stop** if a motor turns that nobody started, a value is written that wasn't ticked, a step says "Done" for something that isn't so, or the stop switch doesn't stop a motor.

## What to save

- The app's telemetry logs (`.tlog`), under Logs → Saved Logs, and the app's own log.
- The drone's `.bin` logs of the armed tests and of 2.36 and 2.37.
- For a failure: the time, what was clicked, what was on the screen.

**Raw logs hold positions and device names. They never go into git or into a public issue.**

## Sources

- ELRS MAVLink: https://www.expresslrs.org/software/mavlink/ and `src/src/rx-serial/SerialMavlink.cpp` in ExpressLRS; backpack: `lib/WIFI/devWIFI.cpp` in ExpressLRS/Backpack
- ArduPilot and ELRS: https://ardupilot.org/copter/docs/common-tbs-rc.html
- ArduPilot d0846bf: `ArduCopter/motor_test.cpp`, `ArduCopter/events.cpp`, `ArduCopter/esc_calibration.cpp`, `RC_Channels::rudder_arm_disarm_check`, `AP_Arming::compass_checks`, `GCS_MAVLINK::handle_rc_channels_override` in `libraries/GCS_MAVLink/GCS_Common.cpp`
- Decisions: [ADR 0005](adr/0005-emergency-stop.md), [0010](adr/0010-motor-test-hold.md), [0012](adr/0012-calibration.md), [0017](adr/0017-firmware.md)
