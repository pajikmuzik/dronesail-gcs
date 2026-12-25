# ADR 0004 — Tailwind 4 tokens + Reka UI instead of daisyUI

- **Status:** Accepted (2026-12-11)

## Context
The app gets a calm, minimal look in light and dark. The product is touch-friendly (44 px minimum targets) and has to be keyboard accessible: dialogs, popovers, tabs and segmented controls must manage focus correctly.

## Decision
- **Tailwind CSS 4** with design tokens as CSS custom properties (`src/ui/tokens.css`), mapped through `@theme`.
- **Reka UI** (MIT, the successor to Radix Vue) as headless, accessible primitives: Dialog, Popover, Tabs, Toggle Group, Select, Slider, Switch, Number Field, Tooltip. All styling is ours.
- **Lucide** icons (ISC), imported per icon and bundled. No icon font, no CDN.
- **daisyUI is dropped**: its component look would have to be overridden almost everywhere, and its dialogs and popovers do less focus management than Reka UI.
- **Design direction:** 2–3 directions are shown as rendered mockups at the start of M0. One is chosen before any component is built, and the choice is recorded in this ADR's appendix.

## Consequences
- More up-front work building the kit in M0, in exchange for full visual control and solid accessibility.
- Component tests cover the behaviours that matter (hold-to-confirm, focus return, keyboard shortcuts).

## Appendix — chosen design direction (M0)
The three directions in `docs/design/directions.html` were reviewed on 2026-12-11. The choice was **A — "Calm graphite"**:
- neutral graphite greys with a single cobalt accent (`#2f62f5` light / `#5b86ff` dark); green/amber/red only for status;
- Inter (variable, bundled) with tabular numerals for every telemetry value;
- glass surfaces only for floating elements over the map (dock, popovers, chips); panels are solid;
- soft elevation, 12–16 px radii, 44 px minimum targets.

The tokens live in `src/ui/tokens.css`. Toasts use our own Pinia store and `ToastHost` (with `aria-live` regions) rather than Reka's toast primitives, which keeps them callable from stores and services.
