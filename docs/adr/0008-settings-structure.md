# 0008 — Settings structure: Flight Controller and Sensors sub-pages

## Status
Accepted (2026-12-21). Supersedes the earlier Setup/Tuning/Geofence layout.

## Context
M4.3 built Setup as a sidebar category with one section per page. The settings now follow the layout that pilots know from other configurators: a **Flight Controller Settings** page with tabs (shown here as sidebar sub-pages) (Frame Type, Motors, RC Input, Ports, PID Tuning, OSD, EKF, Other) and a **Sensors** page with tabs (IMU, Compass, GPS, External Vision, Optical Flow, Rangefinder, HW ID), next to Parameters.

## Decision
- Settings categories: Connection, Parameters, Flight Controller, Sensors, Logs, Firmware, Preferences. Setup, Tuning and Geofence are removed.
- Flight Controller and Sensors have **sub-pages listed in the left sidebar**, under the category, like the M4.3 Setup sections. The page area shows only the open sub-page, titled with its name; there is no tab row on the page. The reference's tab names and order are kept.
- A sub-page is part of the route (`/settings/<category>/<tab>`), so a reload, the back button and a vehicle switch keep it. A category without a sub-page in the URL opens its first one; an unknown one falls back to the first.
- Pre-arm checks (not in the reference) become the first Sensors sub-page, **Health**, together with the M4.3 sensor-health list. Fences stay in the Plan view.
- Every field keeps the M4.2 write path (ADR 0007). Pages never write parameters on their own.
- Parameter names on the pages go through an alias table, because ArduPilot 4.7 renamed many parameters (`RTL_ALT` → `RTL_ALT_M`, `WPNAV_SPEED` → `WP_SPD`, …). A name the vehicle does not have hides its field; the page never guesses.

## Consequences
- The M4.3 pages are shown inside the sub-pages until their rebuilt versions replace them (M4.R1, M4.R3).
- Sub-pages use a wider content area than the single pages (motor table and motor test side by side).
- The sub-page order follows the reference; vehicle-specific sub-pages (Plane, Rover) come later.

## References
- ArduPilot 4.7.1 `apm.pdef.xml` (bundled metadata) for the renamed parameters.
