# ADR 0018: The name DroneSail GCS and its app ID

- **Status:** Accepted (2026-12-22, for M7)

## Context
The app was called "DRC GCS" with the app ID `cz.vut.drc.gcs`. It is published under another name. The operating system names the settings, cache, log and simulator folders after the app ID, so a new ID starts with empty folders.

## Decision
- **Name:** DroneSail GCS. **App ID:** `io.github.pajikmuzik.dronesail`. The ID must not change after the first release: an update with another ID would install a second app without the user's settings.
- **Settings** are copied from the old folder once, at the first start that finds none in the new folder. The old folder is not changed.
- **Recordings and downloaded logs** go to `Documents/DroneSail GCS`. If `Documents/DRC GCS` exists, the app keeps using that one, so nobody has two folders. Texts in the app say "the app's folder in Documents".
- **Caches** (map tiles, parameter descriptions, firmware list) are not copied; they download again. Simulators started from the app begin with new settings.
- **User agent:** `DroneSail-GCS/<version>`. For map tiles it is followed by ` (+https://github.com/pajikmuzik/dronesail-gcs)`, because OpenStreetMap asks for a contact. This replaces the user agent in ADR 0003.
- The library crates keep their `gcs-*` names; the app crate is `dronesail-gcs`.

## Consequences
- The copy of the old settings can be removed once nobody uses a version from before M7.
- `src-tauri/src/identity.rs` holds all of this.
