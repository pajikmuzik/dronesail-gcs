# Logs and files

There are two kinds of logs:

- **Flight logs** (`.bin`) are written by the vehicle on its memory card. They have the most detail.
- **Telemetry recordings** (`.tlog`) are written by this app from what it received.

## Get a flight log

**Settings → Logs → Vehicle Logs** lists the logs on the vehicle. Press **Download**, or **Open** to download it and look at it at once. ArduPilot sends logs only while the vehicle is disarmed. Use USB: over a radio like ELRS each MB takes about a quarter of an hour, so a long log takes hours. That is at 333 Hz; at 250 Hz ELRS has hardly any room for logs. Over a slow radio, downloads work only when `LOG_DISARMED` is 0; otherwise the vehicle would fill its card with small logs.

## Look at a log

![Plots of roll, pitch and altitude, the track on the map and the flight modes below](images/log.webp)

Open it from **Saved Logs**, or choose any file with **Open file…**.

- Pick fields on the left to plot them, for example `ATT.Roll` and `ATT.DesRoll`.
- **Events** lists mode changes, arming, warnings and errors. Press one to go there.
- **Play** replays the flight on the map.
- **Export CSV** saves the plotted fields or a whole message for a spreadsheet.

Where to look first:

| Question | Fields |
|---|---|
| Does it follow its commands? | `ATT.Roll` and `ATT.DesRoll`, `ATT.Pitch` and `ATT.DesPitch` |
| Too much vibration? | `VIBE.VibeX`, `VIBE.VibeY`, `VIBE.VibeZ`: below 30 m/s² is good, above 60 is a problem |
| Is the battery weak? | `BAT.Volt` and `BAT.Curr` |
| Is GPS good? | `GPS.NSats` and `GPS.HDop` |

> A log holds the places you flew, and a flight log can also hold the name of a computer. Think of that before you give it to somebody.

## Files on the vehicle

**Settings → Tools → Files** shows the vehicle's memory card. You can download, upload, rename and delete files and whole folders while the vehicle is disarmed. Deleting has no undo.

Lua scripts belong in **Scripts**. After you upload one, the app offers to restart the scripts. They run only when `SCR_ENABLE` is 1.
