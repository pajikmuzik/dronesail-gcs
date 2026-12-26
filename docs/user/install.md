# Install

There are no installers yet. They come with the first alpha release, for macOS (Apple Silicon), Windows (64-bit) and Linux (64-bit). Until then you build the app from its source code: see [Get it](../../README.md#get-it) in the project's README.

## What the computer needs

- A screen of at least 1024 × 768, in landscape. A mouse or a touch screen both work.
- **Linux:** permission to use serial ports. Most systems give it to the group `dialout` (Arch: `uucp`). Add yourself, then log out and in again:

  ```bash
  sudo usermod -aG dialout "$USER"
  ```

- **Windows and macOS:** current flight controllers need no driver. A telemetry radio with an FTDI, CP210x or CH340 chip may need the driver of the chip's maker.

## Where the app keeps things

| What | Where |
|---|---|
| Telemetry recordings and downloaded logs | `Documents/DroneSail GCS`, in `tlogs` and `logs` |
| Settings and offline maps | the app's own folder, named `io.github.pajikmuzik.dronesail` |

If you used the app under its old name, it copied your settings once and goes on using the folder `Documents/DRC GCS`.

## Updates

When there is a new version, a message says so. **Settings → Preferences → About** has the rest: **Download**, then **Install and restart**. Nothing is downloaded or installed without your press, and **What's new** opens the page of the newest version.

- **Not while a vehicle needs the app.** You can't update while a vehicle is armed, or was armed when it was last heard, nor during a motor test, a calibration, a transfer, flashing or a map download. The page says which one it is.
- **Only the real file.** The app checks the developer's signature of the file and throws away anything else.
- **Save your plan first.** The app starts again, and a plan you haven't saved or uploaded is lost. Settings, recordings and offline maps stay.

| Installed from | How it updates |
|---|---|
| macOS `.dmg`, Windows setup, Linux AppImage | in the app. On macOS the app must be in the Applications folder |
| Linux `.deb` | the app tells you about the new version and opens its page; install the new `.deb` like the first one |

On macOS, the new version may ask again for permissions such as Documents or the local network.

## What the app sends to the internet

- **Map tiles** of the places you look at, from the source you choose. The layers **Offline map** and **Plain** load nothing.
- **A question for the newest version**, 5 seconds after the app starts. It goes to the app's page on GitHub and holds the version you have, nothing about you or your vehicles. Turn it off with **Settings → Preferences → About → Check when the app starts**.
- **Offline areas** you download, from Protomaps or your own address.
- **ArduPilot's firmware list, firmware, parameter descriptions and the QuickTune script**, when you ask for them.

**Report a bug** only opens GitHub in your browser; the app adds nothing to the page.

It has no account and sends no telemetry, positions or logs to anybody.
