# ADR 0003 — MapLibre GL and tile sources allowed in a distributed app

- **Status:** Accepted (2026-12-11). Each provider's terms are re-checked before its layer ships (M2) and before offline download ships (M7).

## Context
The usual source, `tile.openstreetmap.org`, has a tile usage policy that does not allow heavy app use, bulk download or offline prefetch. The app is a public desktop product used in the field, often offline, and anywhere in the world.

## Decision
- **Engine:** MapLibre GL JS (BSD-3-Clause). It gives smooth zoom and rotation (heading-up), WebGL rendering for long tracks and many waypoints, and optional 3D terrain later.
- **Base map:** *Amended 2026-12-11: M2 ships raster layers only (OpenStreetMap standard tiles as the default, Sentinel-2 2016, a user-defined source) plus a plain offline background; the vector base map below moves to M7. Amended again the same day: the Czech-only ČÚZK orthophoto is dropped; the app is worldwide and opens on a world view.* An OSM-derived vector base map stored as a PMTiles file. A small world overview is bundled; regional extracts can be downloaded. It is served by Rust through a `tile://` custom protocol. Attribution: "© OpenStreetMap contributors" (ODbL).
- **Satellite / raster:** fetched through a caching Rust tile proxy (size-capped LRU cache). Allowed sources:

| Source | Licence / terms | Status |
|---|---|---|
| OpenStreetMap standard tiles (`tile.openstreetmap.org`) | Data ODbL; [tile usage policy](https://operations.osmfoundation.org/policies/tiles/): distinct User-Agent, cache ≥ 7 days, no bulk download or offline prefetch, visible attribution | Allowed as the default street map, **viewing only** (see below) |
| EOX Sentinel-2 cloudless **2016** | CC BY 4.0 | Allowed (global, ~10 m/px) |
| EOX Sentinel-2 cloudless 2018+ | CC BY-NC-SA 4.0 | **Not** allowed for a commercial product; re-evaluate if the product stays non-commercial |
| MapTiler / Esri / Mapbox with the **user's own key** | Provider ToS, accepted by the user | Allowed as "custom keyed source"; offline caching only where the provider's terms allow it |
| Google tiles, Bing without a key, unkeyed Esri World Imagery, bulk use of tile.openstreetmap.org | Prohibited by their terms | **Not** offered |
| ČÚZK Ortofoto ČR | CC BY 4.0 | Was allowed; dropped 2026-12-11 (Czech Republic only). A user can still add it as their own source |

- No runtime CDN: the MapLibre JS/CSS, glyphs and sprites are all bundled.
- **Proxy behaviour (M2):** `tile://localhost/{source}/{z}/{x}/{y}` (on Windows `http://tile.localhost/…`). The proxy only knows its built-in sources and the one user source, so the webview cannot be used to fetch arbitrary URLs. It checks that a response is a PNG/JPEG/WebP image, sends an identifying User-Agent, writes tiles atomically, and prunes the least recently used tiles down to 90 % when the cache exceeds its size (Preferences, default 1 GB). A user source can opt out of disk caching when its terms forbid it.
- **OpenStreetMap tiles** follow the policy as read on 2026-12-11. The proxy sends the app's name, version and web page as its User-Agent (ADR 0018); it only fetches tiles the map is showing (no prefetch, never used by the M7 area download); it keeps each tile for 7 days and then fetches it again, serving the cached copy when that fails (offline); it never sends no-cache headers. The attribution control is always expanded, never collapsed behind a button. If the OSMF asks us to stop, or our use grows heavy, switch the default to a keyless provider such as OpenFreeMap (vector, worldwide) or a commercial one.
- Endpoints, checked 2026-12-11: OSM `https://tile.openstreetmap.org/{z}/{x}/{y}.png`; EOX `https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless_3857/default/g/{z}/{y}/{x}.jpg` (the 2016, CC BY 4.0 layer).

## Consequences
- Detailed satellite imagery needs the user's own keyed source; the built-in satellite layer is about 10 m per pixel worldwide. This is an accepted trade-off.
- Until M7, areas are available offline only if they were viewed before (the cache); OSM areas can never be downloaded in advance.
- **Risk:** MapLibre needs WebGL. This is fine on macOS WKWebView and Windows WebView2; WebKitGTK on Linux has been unreliable, and Linux is best effort.

## References
- OSM copyright and attribution: https://www.openstreetmap.org/copyright
- OSM tile usage policy: https://operations.osmfoundation.org/policies/tiles/
- EOX Sentinel-2 cloudless licensing: https://s2maps.eu/
- OpenFreeMap (fallback option): https://openfreemap.org/
