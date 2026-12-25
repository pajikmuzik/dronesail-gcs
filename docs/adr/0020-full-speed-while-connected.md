# ADR 0020: Full speed in the background while connected

- **Status:** Accepted (2026-12-23, for M7.1).

## Context
On the bench the app reported "Link lost" again and again with the USB cable in. Its recordings showed messages received up to 7 s late and its own heartbeats up to 7.6 s apart, while the vehicle's clock ran steadily and nothing was lost.

macOS slows an app down that is left alone in the background (App Nap). After about 5 minutes the app's priority fell from 54 to 4. On an idle computer that did no harm. With all processor cores busy, the app got almost no time: 18.2 s between two heartbeats, and a lost link. In front, the same load did nothing.

This matters beyond the display. The vehicle may start its ground station failsafe when heartbeats stop (`FS_GCS_ENABLE`), and a held motor test depends on a keep-alive (ADR 0010).

## Decision
- While any link is open, being opened or waiting to reconnect, the app holds a macOS activity (`NSProcessInfo beginActivityWithOptions:reason:`). It ends when the last link is closed.
- The option is `NSActivityUserInitiatedAllowingIdleSystemSleep`: no slowing down, but the computer may still go to sleep when nobody uses it. Keeping it awake would be a separate decision.
- The activity ends by releasing its token, which `NSProcessInfo.h` allows. So no `unsafe` code is needed.

## Consequences
- `objc2` and `objc2-foundation` (both MIT) become direct dependencies on macOS. They were already part of the app through Tauri.
- The app uses a little more battery in the background while connected, and none more without a link.
- Windows and Linux are unchanged: the problem was not looked for there.
- The computer going to sleep still ends the heartbeats.

## References
- Apple, `NSProcessInfo.h`: `beginActivityWithOptions:reason:`
