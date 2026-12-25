# ADR 0032 — Installers and the systems they are for

- **Status:** Accepted (2026-12-25, for M9).

## Context
Pilots should be able to use the app without building it. There is no paid certificate from Apple or for Windows yet.

## Decision
| System | File | Needs |
|---|---|---|
| macOS, Apple Silicon | `.dmg` | macOS 13.3 or later |
| Windows, 64-bit | `-setup.exe` (NSIS) | WebView2, which the setup downloads if it is missing |
| Linux, 64-bit | AppImage and `.deb` | a system at least as new as Ubuntu 22.04 |

- **GitHub builds them,** never someone's own computer (`.github/workflows/installers.yml`). Each one is then installed on a clean machine, where `tools/installers/try_start.py` starts the app and waits until its page and map are on screen.
- **macOS:** signed "ad hoc", without an Apple account. Apple Silicon starts no app from the internet without a signature. macOS still makes the user allow the app once in Privacy & Security. The styles need the web view of Safari 16.4, which came with macOS 13.3.
- **Windows:** NSIS only, installed for one user, so it needs no administrator. A second format (MSI) would be one more to test, with nothing gained.
- **Linux:** built on Ubuntu 22.04, the oldest one with WebKitGTK 4.1. A program built on a newer system asks for a newer C library than older systems have.
- **File names** have no spaces: `DroneSail-GCS_<version>_<system>`.

## Consequences
- An ad-hoc signature changes with every version, so macOS may ask for its permissions (Documents, local network) again after an update.
- When GitHub drops its Ubuntu 22.04 machines, the build has to move into a container or the oldest supported system changes.
- The Linux machines at GitHub have no system language (`LANG=C`), so every build is also tried that way. The first try found an empty window there, because WebKitGTK then reports the invalid language "C" (`src/app/systemLanguage.ts`).
- The window opens at 1440×900, or smaller and centred if the screen has less room (`preventOverflow`, `center`). It can be made as low as 600 px: a Full HD laptop at 150 %, which is what Windows sets on most of them, leaves about 640. The Windows test checks that the whole window is on the screen, once at 1280×720.
- The machines at GitHub have no serial port, radio or real graphics card. That needs a test on real computers.

## References
- https://v2.tauri.app/distribute/sign/macos/
- https://v2.tauri.app/distribute/windows-installer/
- https://v2.tauri.app/distribute/appimage/
- https://support.apple.com/en-us/102445
