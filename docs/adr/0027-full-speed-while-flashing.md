# ADR 0027: Full speed in the background while flashing

- **Status:** Accepted (2026-12-24, for M7.1). Extends ADR 0020.

## Context
ADR 0020 keeps the app at full speed only while a link is in use. A flash or test run closes the links first, so the protection against macOS' slowing down (App Nap) ended just when it began. On the bench the app was at the low priority (4) of a slowed-down app while it waited for a board.

On an idle computer that did no harm: the 180 s wait ended on time. ADR 0020 describes what happens on a busy one: no processor time for up to 18 s. A bootloader waits only about 5 s after power-up, so the app could miss it. An erase and a write would run without the protection too.

This was found while looking for the reason why a board plugged in again wasn't noticed (finding 32). It was not that reason.

## Decision
- The app also holds the macOS activity of ADR 0020 while a flash or test run is running: from its start, before any link is closed, until its end. The wait for the board counts.
- The option stays the same: the computer may still go to sleep when nobody uses it.

## Consequences
- The search for the board, the board check, the erase and the writing are unchanged.
- The computer going to sleep can still interrupt a flash. The bootloader stays, so the flash can be repeated.

## References
- ArduPilot, `Tools/AP_Bootloader/AP_Bootloader.cpp`: `HAL_BOOTLOADER_TIMEOUT`
