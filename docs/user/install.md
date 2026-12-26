# Install

Get the file for your computer from the **[newest release](https://github.com/pajikmuzik/dronesail-gcs/releases/latest)**. Download it only from there.

| Your computer | File |
|---|---|
| [Mac with Apple Silicon](#macos), macOS 13.3 or later | `…_macos-arm64.dmg` |
| [Windows](#windows), 64-bit | `…_windows-x64-setup.exe` |
| [Ubuntu 22.04, Debian 12, Mint 21, or newer](#linux-with-deb) | `…_linux-x64.deb` |
| [Another Linux](#linux-with-the-appimage), as new as Ubuntu 24.04 | `…_linux-x64.AppImage` |

There is no installer for Macs with an Intel processor. You can [build the app](../../README.md#build-it-yourself) from its source.

**macOS and Windows will warn you.** Apple and Microsoft know only developers who pay for a certificate, and this project doesn't have one yet. The warning says that they don't know the app, not that something is wrong with it. You can [check the file](#check-that-the-file-is-the-real-one) yourself.

## macOS

1. Open the `.dmg` and drag **DroneSail GCS** to **Applications**.
2. Open it from Applications. macOS says that it couldn't verify the app. Click **Done**, not "Move to Trash".
3. Open **System Settings → Privacy & Security**, scroll down to the message about DroneSail GCS and click **Open Anyway**. Confirm with your password.

macOS asks this only once. Later it may ask for the Documents folder, where the app keeps its recordings, and for the local network, which it needs for UDP and TCP links.

## Windows

1. Your browser may say that the file isn't commonly downloaded. Choose to **keep** it.
2. Start it. At "Windows protected your PC" click **More info**, then **Run anyway**.
3. Follow the setup. It installs for you only and needs no administrator.

If Windows offers no way to go on, **Smart App Control** blocks it. You can't make an exception there, and turning it off lowers the protection of the whole computer, so we don't advise it for this app.

## Linux with .deb

In the folder with the file:

```bash
sudo apt install ./DroneSail-GCS_*_linux-x64.deb
```

A note about the user `_apt` is harmless. To remove the app: `sudo apt remove drone-sail-gcs`.

## Linux with the AppImage

Make the file executable, then start it. It needs no installation; put it where it can stay.

```bash
chmod +x DroneSail-GCS_*_linux-x64.AppImage
```

```bash
./DroneSail-GCS_*_linux-x64.AppImage
```

It brings most of its libraries along. Their licences are in the file, and `…_AppImage-libraries.txt` beside it names them with their source.

## Check that the file is the real one

You don't have to, but it is quick. The release has a file `SHA256SUMS.txt` with the checksum of every file. Put it into the same folder.

macOS and Linux (the file you downloaded must say `OK`):

```bash
shasum -a 256 --check --ignore-missing SHA256SUMS.txt
```

Windows, in PowerShell (compare with the line in `SHA256SUMS.txt`):

```powershell
Get-FileHash .\DroneSail-GCS_*-setup.exe
```

That shows a damaged download. Whether GitHub really built the file from this project's source, [GitHub's own tool](https://cli.github.com) can prove:

```bash
gh attestation verify FILE --repo pajikmuzik/dronesail-gcs
```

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
