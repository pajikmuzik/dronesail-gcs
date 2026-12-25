import type { StyleSpecification } from 'maplibre-gl'

/** Reads a design token so the map follows the light/dark theme. */
export function tokenColor(name: string, fallback: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return value || fallback
}

/**
 * The empty style the map starts with; `applyOfflineMap` and `applyBasemap`
 * add the maps. Without `glyphs`, labels are drawn from the app's own font.
 */
export function emptyStyle(): StyleSpecification {
  return {
    version: 8,
    sources: {},
    layers: [
      {
        id: 'background',
        type: 'background',
        paint: { 'background-color': tokenColor('--map-background', '#e4e7e4') },
      },
    ],
  }
}
