# ADR 0016 — File browser over MAVFTP

- **Status:** Accepted (2026-12-22, maintainer started M5.1 and chose the points marked *maintainer* below). Checked against ArduPilot master d0846bf (`libraries/GCS_MAVLink/GCS_FTP.cpp`, `libraries/AP_Filesystem`, `libraries/AP_Scripting`) and in SITL.

## Context
ArduPilot answers MAVLink FTP: it lists folders, reads, writes, renames and deletes files. All files on the drone belong in one place: uploading scripts, and downloading several files at once.

FTP in ArduPilot has no armed check of its own, does not report a short write, and deletes for good.

## Decision

### What is allowed when
- **While armed, folders can be looked at and nothing else** *(maintainer)*. The core refuses the rest and stops a running transfer when the vehicle arms, or when an arm command is on its way. Even browsing has a price: ArduPilot sends telemetry at a quarter of its rate while it answers FTP.
- **Everything under an `@` name is read-only.** `@SYS` (status) and `@ROMFS` (built into the firmware) can't be changed anyway. A file written to `@PARAM/param.pck` would set parameters, past the rules of ADR 0005.

### On the vehicle
- **Deleting covers several files at once and folders with all they hold** *(maintainer)*. The folders are searched first, so the question names what goes and says how many files. There is no undo. Files go before folders; a folder that has gained a file in the meantime stays.
- **An upload never leaves half a file under the real name.** It goes to `<name>.part`, is checked with the vehicle's CRC of the stored file, and is then renamed. Replacing a file needs a yes that names it, also for a `.part` file that is there already. If the link breaks while the new file takes the old one's place, the app says that the new one may still be under its `.part` name.
- New names are plain ASCII without `\ / : * ? " < > |`. The cards use an old code page, so other letters would come back changed.
- Uploads are limited to 16 MiB.

### On the computer
- **Each download asks for the folder** *(maintainer)*. Several files and whole folders go into it one after the other. An existing file is never overwritten: the new one gets a number. Names from the vehicle are made safe first, so they can't point outside the folder.
- One bad file does not end the rest. Arming, a lost link or a silent vehicle does.

### Scripts
- **After a change in the scripts folder the page offers "Restart scripts"** *(maintainer)*, only while disarmed. ArduPilot loads scripts at start-up or on `MAV_CMD_SCRIPTING` with "stop and restart". It accepts that command even with scripting off, so the page looks at `SCR_ENABLE` and says when scripts won't run at all.

### The protocol
- File work uses session 0 and frees it with `TerminateSession`. The parameter download uses other sessions, so the two never reset each other.
- ArduPilot answers a request that repeats the last sequence number from memory, without doing it. The numbers therefore go on from one job to the next, for each vehicle on its own, and start at random when the app starts.
- Folders are listed with `ListDirectoryWithTime`, which gives the time of each file. Older firmware doesn't know it (it answers "unknown command" or plain "fail"); then the plain list is used and times show "—".
- `@SYS` files report a made-up size of 100,000 bytes; the size shows "—".

### The page
- Settings › Tools › Files. Buttons lead to the card, scripts, logs, status files and built-in files. Scripts and logs are in `/APM` on flight controllers and at the top in SITL, which the card's own list tells.
- One job at a time. It goes on when the page is left.

## Consequences
- If the vehicle arms or the link breaks during an upload, a `.part` file can stay on the card. The next upload of that name asks to replace it, or it can be deleted.
- Files whose names have letters outside ASCII are listed with a replaced letter and can't be opened.
- Boards that log to a flash chip have no log files. ADR 0015's download works there.
- Some Linux boards keep scripts elsewhere; the Scripts button then says the folder is missing and the pilot browses to it.
- FTP can be switched off on the vehicle (`BRD_OPTIONS`); then requests time out.

## References
- https://mavlink.io/en/services/ftp.html
- https://ardupilot.org/copter/docs/common-lua-scripts.html
- https://mavlink.io/en/messages/ardupilotmega.html#MAV_CMD_SCRIPTING
