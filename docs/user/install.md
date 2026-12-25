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

## What the app sends to the internet

- **Map tiles** of the places you look at, from the source you choose. The layers **Offline map** and **Plain** load nothing.
- **Offline areas** you download, from Protomaps or your own address.
- **ArduPilot's firmware list, firmware, parameter descriptions and the QuickTune script**, when you ask for them.

**Report a bug** only opens GitHub in your browser; the app adds nothing to the page.

It has no account and sends no telemetry, positions or logs to anybody.
