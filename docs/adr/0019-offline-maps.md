# ADR 0019: Offline maps

- **Status:** Accepted (2026-12-22, for M7). Adds the vector base map that ADR 0003 left for M7.

## Context
Without internet the app showed only map tiles that had been looked at before. OpenStreetMap's tile server forbids downloading areas in advance (ADR 0003), so offline areas need another source.

Protomaps publishes a daily build of OpenStreetMap as one PMTiles file for the whole world (140 GB on 2026-12-22). A PMTiles file can be read in parts, so an area can be cut out of it without a server of our own. About seven daily builds are kept.

## Decision
**World overview.** Zooms 0 to 5 of the whole world are part of the app (`crates/gcs-maps/assets/world.pmtiles`, made by `tools/maps/world_overview.py`).

**Areas.**
- The user marks an area on the map and sees its size before anything is downloaded. An area holds zooms 6 to 15; closer views are drawn from zoom 15.
- One area can have up to 500 MB. A download starts only when the disk has room for it and 200 MB more.
- Only the parts of the file that the area needs are read, once. The map never loads anything from the publisher while it is being looked at.
- If the publisher replaces the file during a download, the download fails and says so; parts of two builds are never mixed.
- A file appears under its final name only when it is complete. An interrupted download leaves nothing that the map would show.
- The address can be changed in Preferences to any PMTiles file with the same layers. This is the way out if Protomaps moves the builds or asks apps not to use them.

**Showing it.**
- "Offline map" is a base layer of its own, in a light and a dark style (`@protomaps/basemaps`). Under every other base layer a few of its shapes (land, water, main roads, borders) fill the places where tiles are missing. "Plain" stays empty.
- The tile proxy serves it as `tile://localhost/offline/{z}/{x}/{y}`. A tile that isn't there is a 404, and MapLibre enlarges the nearest one it has (`sparse`).
- Labels are drawn with the app's own font, so no map fonts are bundled. English names are preferred, then local ones.
- Attribution: "© OpenStreetMap contributors, Protomaps, ESA WorldCover", always visible.

**Marking an area.** The frame stays still and the map moves under it. Handles on the map would be small to grab, and hard to use by touch.

**Preferences** becomes a category with two sub-pages, General and Map, in the way of ADR 0008.

**New dependencies:** `pmtiles` (MIT or Apache-2.0), `fs4` for the free disk space (MIT or Apache-2.0), `@protomaps/basemaps` (BSD-3-Clause); for tests only `@maplibre/maplibre-gl-style-spec` (ISC), which MapLibre already uses.

## Consequences
- 20 × 20 km around a city are 15 MB and took 8 s (2026-12-23). 100 × 100 km are about 140 MB.
- An area gets older until it is deleted and downloaded again; the list shows its date.
- An area can't cross the 180° meridian.
- **Risk:** Protomaps says that the addresses may change and discourages linking to the files directly. The app reads each area once and names itself in the user agent. Whether many users may do this is not written anywhere; ask Protomaps before the app has many users.
- There are no offline satellite images.

## References
- Protomaps builds: https://docs.protomaps.com/basemaps/downloads
- PMTiles format, version 3: https://github.com/protomaps/PMTiles/blob/main/spec/v3/spec.md
- OpenStreetMap attribution: https://www.openstreetmap.org/copyright
