# ADR 0035: Updates from inside the app

- **Status:** Accepted (2026-12-26, for M9)

## Context
An alpha gets faults fixed often, and a pilot with an old version keeps the faults. But this app is in use while motors turn: replacing it closes every connection. The update is also the one way by which somebody else's program could reach many pilots at once.

## Decision
**The pilot decides.** The app asks GitHub for the newest version 5 seconds after it starts. This can be turned off. Download and install each need a press, and the install a second yes.

**Never while a vehicle needs the app.** The core names one reason (`GcsSnapshot::update_blocker`, `UpdateBlocker`):

- a motor test runs, or a motor may still turn after it (ADR 0024);
- a vehicle is armed or is being armed. A vehicle that was armed when it was last heard counts as armed;
- a calibration runs, or a compass result isn't saved yet;
- a transfer, a parameter write or a command is unfinished;
- a board is being flashed or a map is being downloaded.

There is no notice then, and the buttons are off. The page is not trusted with this: `src-tauri/src/updates.rs` asks again before the download, before the files are replaced and before the restart. Flashing can't start while an update is being installed.

**Only signed files.** `tauri-plugin-updater` checks a minisign signature against the public key in `tauri.conf.json`. The signature must also name the version (`requireSignedVersion`), so an old signed file can't be offered as a new one. The version must be higher than the running one.

- The maintainer alone has the private key and its password. Neither is in the repository, and no AI assistant handles them.
- Without a public key in the configuration, the app only shows new versions and opens their page.

**Only from GitHub.** The app downloads `latest.json` from the newest release and the file it names, over HTTPS, from `github.com` or `githubusercontent.com`. We download the file ourselves instead of with the plugin, because the plugin follows a redirect to any server and has no limit for the size. The only thing sent is the app's name and version, as with every download.

**Where the app can replace itself:**

| Installed from | Update |
|---|---|
| macOS `.dmg`, once the app is in a normal folder | in the app |
| Windows setup | in the app; the setup shows its progress and asks nothing |
| AppImage | in the app |
| `.deb`, or anything else | a notice and the release's page. The package belongs to the system and needs an administrator |

An app that runs from the disk image, or that macOS runs from a hidden copy, says that it must be moved to Applications first.

## Consequences
- If the private key is lost, installed apps can't update any more; every pilot has to install by hand once. If it is stolen, somebody could sign a false update, but would also need the GitHub account to publish it.
- A vehicle whose connection the pilot closed is no longer known, so it doesn't block an update even if it is armed.
- A pilot who installs an older version by hand stays on it until they press **Download**.
- The version stands in `Cargo.toml`, `package.json` and `tauri.conf.json`; a test checks that they agree.
- On macOS the app starts the new version with `/usr/bin/open`. An app that starts itself directly comes up behind the other windows, where its page sleeps.
- The downloaded file is kept in memory (at most 400 MB) and is gone when the app closes.

## References
- https://v2.tauri.app/plugin/updater/
- https://jedisct1.github.io/minisign/
