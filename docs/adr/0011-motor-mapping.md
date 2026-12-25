# ADR 0011 — Guided motor mapping

- **Status:** Accepted (2026-12-22, for M4.R4c). Checked against ArduPilot master `ArduCopter/Copter.cpp`, `AP_MotorsMulticopter.cpp`, `AP_BLHeli.cpp`, `AP_HAL_ChibiOS/RCOutput_serial.cpp` and in SITL (`sitl_motor_mapping`).

## Context
A multicopter flips on take-off when a motor is on the wrong output or turns the wrong way. The pilot can see both on the bench; the GCS can work out the fix. What ArduPilot does:
- **`SERVOn_FUNCTION`** says which motor an output drives. The vehicle re-reads it every second (`one_hz_loop` → `enable_aux_servos`), so exchanging motors between outputs works without a reboot. Rates and DShot modes are set per output at boot, so this holds only among outputs that already drive a motor.
- **A motor without an output stops arming** ("no SERVOx_FUNCTION set to Motor1", `AP_MotorsMulticopter::arming_checks`). While two functions are being exchanged one motor has no output, so a half-written exchange cannot be armed by the normal way.
- **Spin direction** belongs to the ESC and its wires, not to the mapping. `SERVO_BLH_RVMASK` (a bit per output) makes the autopilot tell the ESC to reverse. It works only with DShot (`MOT_PWM_TYPE` 4–7) and an ESC type (`SERVO_DSHOT_ESC` ≠ 0), is read at boot, and is sent only for set bits: after clearing one, the ESC forgets it at its next power cycle. BLHeli passthrough (`SERVO_BLH_MASK`/`AUTO`), which the plan asked for, is not needed.

## Decision
- **Same unlock and guards as the motor test** (ADR 0009, 0010); it lives in the same card and uses the same held test. Locking, arming, a lost link or another vehicle closes it with nothing written.
- **A motor never starts without a press.** The plan let the next motor start by itself; hands may still be near the frame. Each press spins one motor for 2 s at 8 % (3–20 %); the pilot then taps where it spun and which way it turned, or "Nothing spun". Spin again and Back are always there. The picture shows no expected order or direction while asking, so it does not suggest the answer, and a place can be taken only once.
- **It starts only when every motor is on exactly one output.** Otherwise the page names the missing or doubled motor.
- **Only flat frames** (quad, hexa, octa). On coaxial frames (octaquad, Y6) the motor tables do not say which motor of a pair is on top, so a tap could not be turned into a motor.
- **Review before writing.** Each output with its present and new motor and whether it turns the right way. Functions are only exchanged among the motors that spun: if one is moved to the place of a motor that did not spin, nothing can be written until that one works.
- **Direction:** where the reversal above works, a tick (on by default) adds the bits to the same Write. It is not offered when one of the outputs is in 3D mode (`SERVO_BLH_3DMASK`), where "reversed" means something else. Otherwise the page says to swap two of the motor's three wires.
- **Write** sends one parameter at a time (as RC calibration), checking before each that the vehicle is still there and disarmed. If one fails, the review stays open with what is left, and says not to fly.
- **The review belongs to one vehicle and one set of values.** If the vehicle changes, or anything else changes the frame, an output function or the ESC settings, guided mapping closes. It is not offered while such a change waits for a reboot: the motors would still behave as before, and a second run would turn a fresh reversal back.
- **Then check again:** the same steps once more. When all is right the page says so. The page waits 1.5 s after the last write, so the vehicle uses the new functions before a motor can spin.

## Consequences
- The mapping trusts the pilot's eyes; the second pass is what catches a wrong tap.
- A frame set to the wrong `FRAME_TYPE` gives a wrong mapping. The page names the frame it assumes.
- Changing these steps or limits needs the maintainer's approval (a safety-affecting change).
