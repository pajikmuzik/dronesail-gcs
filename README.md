# DroneSail GCS

A desktop ground control station for [ArduPilot](https://ardupilot.org): multicopters, planes, QuadPlanes, rovers and boats. It is calm to look at, works with touch, and never shows a value it doesn't know.

![The Live view during a simulated flight: horizon, actions and messages on the left, the map with the mission in the middle, the values on the right](docs/user/images/live.webp)

> [!WARNING]
> **This is alpha software, and it controls real aircraft.**
>
> - It can have faults, also in functions that worked before.
> - **The pilot is always responsible** for the vehicle, for people and property around it, and for the rules where it flies.
> - Keep an RC transmitter ready to take over. This app must never be the only way to control a vehicle.
> - Take the propellers off before you set up or test a vehicle on the ground.
> - You use it at your own risk. As far as the law allows, the author and contributors are not responsible for any injury, damage or loss that comes from using this app or a vehicle controlled with it.

## What it does

- **Connect** over USB, a telemetry radio, UDP or TCP, or to ArduPilot's simulator. Several links at once, forwarding to other programs, and a recording of every session.
- **Fly:** map, horizon, values and actions, with an emergency stop that must be held. Old values are greyed out, unknown ones show as "—".
- **Plan** missions, surveys, fences and rally points. Opens and saves the files of Mission Planner and QGroundControl.
- **Set up:** a step-by-step guide for a new multicopter, calibration, motor test, failsafes, arming checks and all parameters with their descriptions.
- **Look at logs:** download them from the vehicle, plot fields and replay the flight on the map.
- **Offline maps,** files on the vehicle, and firmware (experimental).

| | |
|---|---|
| ![Plan: a mission on the map, its items on the left, the selected waypoint on the right](docs/user/images/plan.webp) | ![First setup: the ten steps for a new multicopter, each with its state](docs/user/images/first-setup.webp) |
| ![Health: the vehicle is ready to arm, and a green dot beside every arming check](docs/user/images/health.webp) | ![A flight log: plots of roll, pitch and altitude beside the track on the map](docs/user/images/log.webp) |

## What was tested

The setup, the links and the motor functions were tested on **one real quadcopter on a bench**, on macOS, and a shorter list of tests also on one Windows and one Ubuntu computer. **Everything in the air was tested only in ArduPilot's simulator**, and so were planes, rovers and boats. Nobody has flown with this app yet. The details are in [What was tested, and on what](docs/user/tested.md).

## Get it

Installers for macOS (Apple Silicon), Windows and Linux are on the **[releases page](https://github.com/pajikmuzik/dronesail-gcs/releases/latest)**. macOS and Windows will warn you about an unknown developer; the **[install guide](docs/user/install.md)** shows what to do.

## Build it yourself

### Requirements

| Tool | Version | Notes |
|---|---|---|
| Node.js | 24 LTS or newer | `npm` comes with it |
| Rust | stable (1.95+, edition 2024) | via `rustup` |
| macOS | Xcode Command Line Tools | `xcode-select --install` |
| Windows | Microsoft C++ Build Tools, WebView2 | see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) |
| Linux | `libwebkit2gtk-4.1-dev` and friends | see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) |

**Homebrew rustup on macOS:** Homebrew's `rustup` is keg-only, so `cargo` is not on `PATH` by default. Add this to your shell profile:

```bash
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
```

### Run

```bash
git clone https://github.com/pajikmuzik/dronesail-gcs.git
```

```bash
cd dronesail-gcs && npm install
```

```bash
npm run tauri dev
```

The first run compiles the Rust side, which takes a few minutes. No drone? The [simulator](docs/user/connect.md#simulator) flies a virtual one, and nothing can break.

## Read more

- **[User guide](docs/user/README.md)**
- [Problems](docs/user/problems.md), and **Report a bug** at the bottom of the list in the app's Settings
- For developers: [development](docs/DEVELOPMENT.md), [architecture](docs/ARCHITECTURE.md), [decisions](docs/adr/README.md), [roadmap](docs/ROADMAP.md)

## Help is welcome

DroneSail GCS was developed to help other pilots. Any help with development and testing is appreciated: see [how to contribute](docs/CONTRIBUTING.md) and [how to test with a real drone](docs/DRONE_TESTING.md). Reports from vehicles, radios and systems we don't have help most. Please keep to the [code of conduct](CODE_OF_CONDUCT.md), and report security problems [privately](SECURITY.md).

## Licence

Copyright (C) 2026 Pavel Mužík

DroneSail GCS is free software: you can redistribute it and/or modify it under the terms of the [GNU General Public License](LICENSE) as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.

Work of others in the app:

- Parameter descriptions: [ArduPilot](https://github.com/ArduPilot/ardupilot), GPL-3.0 (`src-tauri/resources/param-meta`)
- Offline world map: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL, made with [Protomaps](https://protomaps.com) (`crates/gcs-maps/assets/world.pmtiles`)
- Open-source packages: [THIRD-PARTY.md](THIRD-PARTY.md)

Built and tested with the help of the Drone Research Center at [Brno University of Technology](https://www.vut.cz/en/), which the author is part of.

Developed with [Claude Code](https://claude.com/claude-code), Anthropic's AI coding assistant. It is credited as co-author in the commits it helped to write.
