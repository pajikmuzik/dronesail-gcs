# ADR 0014 — OSD editor: fonts, writing on drop, and the parameter menus

- **Status:** Accepted (2026-12-22, maintainer started M4.R7 and chose the behaviours marked *maintainer* below). Checked against ArduPilot master d0846bf (`libraries/AP_OSD`) and in SITL Copter (`sitl_osd_menu`, `sitl_osd_screens`).

## Context
ArduPilot draws its on-screen display (OSD) on up to six screens of character cells. Every item has three parameters: on, column and row. Placing them by typing numbers is slow, so the page needs a picture to drag on.

Three things need a decision. A true picture needs the OSD font, and the fonts in ArduPilot's `libraries/AP_OSD/fonts` come from the INAV and Betaflight projects, which are GPL; no other licence is given for them. This app is proprietary and copies no GPL code (ADR 0001). A place is two parameters, while ADR 0007 allows one write for one edit. And the lines of the parameter menus (screens 5 and 6) are not usefully set through their parameters: those hold internal keys of the firmware.

## Decision

### Fonts
- **No OSD font file or glyph is shipped, copied or redrawn from one.** The canvas writes text in the app's own mono font, one character per cell, and uses our own line drawings for symbols.
- The canvas shows **which cells** an item takes, which is what matters for placing it. The page says that it does not show the exact characters.
- Widths and shapes follow `AP_OSD_Screen.cpp`; all values are examples. `OSDn_FONT` stays an ordinary setting.

### Picture
- PAL 30×16 or NTSC 30×13 is a choice of the view only: the camera decides it, and no parameter holds it. MSP DisplayPort uses the grid of `OSDn_TXT_RES`.
- Items outside the picture, cut off, or over another item are marked. This is a note, not a block: such places are legal.
- Items that only DJI goggles draw are listed only for that display.

### Writing
- **Letting go of an item writes it at once while disarmed** *(maintainer)*: the column, then the row, each verified as in ADR 0007 and only if it changed. An axis that was not moved is never written, even if the item is outside the picture. This changes "one edit, one write" of ADR 0007 for places on this page only.
- **Undo** puts the last change back. Steps not written yet are only dropped.
- Steps with the arrow keys or the +/− buttons are written together, 0.7 s after the last one.
- **Armed, nothing is written without the 1.5 s hold.** Changes collect and one hold writes them all. If the vehicle arms while changes are being written, the rest waits for a hold, with the newest place of each item. Changes that wait are never written by disarming alone.
- If the vehicle stops answering or is busy, what was not written waits in the same way, for a press of Write (a hold when armed).
- A failed write stops the change, and the canvas shows what the vehicle holds. Changes are dropped when another vehicle becomes active. Leaving the page or the screen keeps finished steps, not an unfinished drag.
- Turning the OSD or a screen on or off hides or shows its parameters (`AP_PARAM_FLAG_ENABLE`), so the list is read again.

### Parameter menus (screens 5 and 6)
- **Full editor** *(maintainer)*: places as above, plus the setting each of the nine lines changes.
- A line is read with `OSD_PARAM_SHOW_CONFIG` and set with `OSD_PARAM_CONFIG`, ArduPilot's own messages. A set line runs alone and is read back and compared. A read changes nothing, so it runs beside other work and gives way to the next request.
- One set changes eight parameters of that line, so the app reads those again, after a parameter download if one is running.
- With a step of 0 the vehicle chooses the range itself; the page offers this as "Automatic range". Named lists (functions, modes, protocols) bring their own range.
- **An automatic range is sent back to the vehicle as a fixed one.** ArduPilot uses the range it guesses but does not save it, so after a restart the line would have the range of the setting it held before; SITL showed a rate gain with steps of 2.5. It also skips saving a range equal to the one in use, so a narrower range goes first, then the real one. If the vehicle guesses no usable range (a negative value gets a negative step), the page asks for limits.
- Lines have their own Write button, with the hold when armed. Undo does not cover them.

## Consequences
- What the pilot sees can differ in character shapes and in the width of real values. It was not compared with a real OSD picture, analog or digital.
- ArduPilot refuses to arm while a menu screen is shown ("In OSD menu"), and the menus work only while disarmed.
- Items added by later firmware appear by their parameter name in the group "Other".
- Shipping a font later needs one with a permissive licence and a new ADR.

## References
- https://ardupilot.org/copter/docs/common-osd-overview.html
- https://ardupilot.org/copter/docs/common-paramosd.html
- https://mavlink.io/en/messages/ardupilotmega.html#OSD_PARAM_CONFIG
- ArduPilot `libraries/AP_OSD/AP_OSD_Screen.cpp`, `AP_OSD_ParamScreen.cpp`, `AP_OSD_ParamSetting.cpp`, `fonts/README.md`
