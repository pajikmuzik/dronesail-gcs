# ADR 0002 — TypeScript frontend with types generated from Rust

- **Status:** Accepted (2026-12-11)

## Context
The UI and the core share many structured types: telemetry topics, link states, command results and transfer progress. Hand-written duplicates drift apart.

## Decision
- **Frontend:** Vue 3 `<script setup lang="ts">` with `strict: true`. Typechecked with `vue-tsc`.
- **Type generation:** Rust DTOs and enums in `gcs-types` derive `specta::Type`. `tauri-specta` generates `src/bindings/` with all command wrappers and Channel payload types.
- **Freshness check:** the bindings are committed. CI regenerates them and fails on any diff.
- **Fallback:** if `tauri-specta` (still RC for Tauri 2) blocks us, switch to `ts-rs` for types only, with hand-written `invoke` wrappers. That switch is recorded as a superseding ADR.

## Consequences
- Units and meanings live once, in Rust doc comments, which specta carries into the TS output. Field names include the unit (`alt_rel_m`).
- The frontend is TypeScript instead of JavaScript. Strict mode catches null/"no data" mistakes, which the "honest UI" rule depends on.
