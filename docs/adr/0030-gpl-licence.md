# ADR 0030 — GPL-3.0-or-later, and which licences may go into the app

- **Status:** Accepted (2026-12-24). Replaces the licensing part of [ADR 0001](0001-rust-core.md).

## Context
Until now the project was private, with permissive dependencies only, so that any licence stayed possible. Now it is published. The app ships ArduPilot's parameter descriptions, which are generated from ArduPilot's source and are GPL-3.0. A program that contains them has to be under a licence that fits.

## Decision
- **GPL-3.0-or-later** for the whole project, Copyright (C) 2026 Pavel Mužík. "Or later" lets the project move to a later GPL without asking every contributor. The parameter descriptions themselves stay under ArduPilot's licence.
- **What may go into the app:** packages under MIT, Apache-2.0, BSD, ISC, Zlib, 0BSD, Unicode-3.0, CDLA-Permissive-2.0, MPL-2.0 or OFL-1.1 (fonts). All of them may be combined with GPLv3. Apache-2.0 fits version 3 but not version 2, so "GPL-2.0-only" code can't be used. Code under GPL-3.0 or LGPL-3.0 is allowed too, but none is used today; it needs a note here.
- **A new licence** needs a look at the FSF's list first, then an entry in `about.toml` (Rust) or `tools/licences/generate.mjs` (npm) and here.
- **`npm run licences` lists what is really in the app:** the Rust packages of all three systems from `cargo-about`, without tools used only for building or testing, and the npm packages that the bundler puts into the app. It fails on any licence outside the list. The result is `THIRD-PARTY.md`, and Settings → Preferences → About shows it with every licence text. CI runs it too, and fails when the list is out of date.
- **The map data** in the app comes from OpenStreetMap under the ODbL, which covers the data and not the program. The map and the About page name it.
- **The AppImage** also carries system libraries of Ubuntu, many of them under the LGPL. That is separate from this list; see [ADR 0036](0036-releases.md).
- **ArduPilot's OSD fonts** are still not shipped ([ADR 0014](0014-osd-editor.md)): their licence isn't stated clearly.

## Consequences
- Anyone who passes the app on must offer its source under the same licence.
- Code from GPLv3 projects such as Mission Planner or QGroundControl could now be used, with their copyright notices. Rewriting is still preferred, because the design differs.
- Changing to a licence other than the GPL later needs the agreement of everyone who has contributed.
- After a change of dependencies, run `npm run licences` and commit the two files. It needs `cargo-about` 0.9.3.
- Two npm packages ship without a licence file. Their texts are in `tools/licences/texts`, copied from the projects' own pages.

## References
- GPLv3: https://www.gnu.org/licenses/gpl-3.0.html
- Licences that fit the GPL: https://www.gnu.org/licenses/license-list.html
- ArduPilot's licence: https://ardupilot.org/dev/docs/license-gplv3.html
- OpenStreetMap: https://www.openstreetmap.org/copyright
- cargo-about: https://github.com/EmbarkStudios/cargo-about
