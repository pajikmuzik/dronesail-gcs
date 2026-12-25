# ADR 0026: The E-stop is sent after the hold, with no question

- **Status:** Accepted (2026-12-23, for M7.1). Amends ADR 0005.

## Context
ADR 0005 asked twice before a force disarm: hold the button for 1.5 s, then confirm in a dialog that explains what happens to this vehicle type. It was used with a real drone (step 2.29 of `docs/DRONE_TESTING.md`). In an emergency the dialog costs time, and its button is in another place than the one just held.

## Decision
- **The force disarm is sent as soon as the button has been held for 1.5 s.** No dialog follows.
- **The hold is the only protection against a mistaken press, so it stays at 1.5 s.** Letting go earlier, or sliding off the button (with a finger too), sends nothing, and the next press starts from zero. Only the main mouse button, a finger or Space/Enter counts. One press sends one stop.
- The rest of ADR 0005 stays: the command, that the button works only while the vehicle is armed, that the stop goes to the vehicle that was active when the button was pressed, and the plane's label "Hold: disarm – glide or fall".
- **A hold that has begun goes on when the vehicle goes silent or disarms meanwhile.** A radio that drops out for a moment must not cancel an emergency stop, and a force disarm of a disarmed vehicle does nothing. If the vehicle can't be reached at the end of the hold, the app says so.
- **Arm, disarm, force arm and reboot keep their questions.** Motor test and flashing keep their own steps.

## Consequences
- The motors stop sooner: the time to read and press the second button is gone.
- **A mistaken hold of 1.5 s in the air makes a multicopter fall.** Nothing asks again.
- What happens to the vehicle is no longer explained at that moment. The first-start guide and `docs/user/fly.md` explain it for a multicopter, and the label does for a plane.
- If another vehicle becomes the active one during the hold, the stop still goes to the first one. There is no dialog any more that says so.
