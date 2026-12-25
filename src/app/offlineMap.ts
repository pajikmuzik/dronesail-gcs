import type { ExpressionSpecification, LayerSpecification, Map as MapLibreMap } from 'maplibre-gl'
import { layers, namedFlavor } from '@protomaps/basemaps'
import { tileUrl } from '@/services/gcsApi'

/**
 * The offline vector map (ADR 0019): the world overview that comes with the
 * app and the areas the user downloaded, from the tile proxy's source
 * `offline`. Selected as the base map it shows everything; under a raster
 * base map a few shapes fill the places where tiles are missing.
 */
export const OFFLINE_SOURCE = 'offline'
const PREFIX = 'offline-'

/** `under`: without labels, below a raster base map. */
export type OfflineMode = 'full' | 'under' | 'off'

export interface OfflineMapState {
  mode: OfflineMode
  theme: 'light' | 'dark'
  /** Changes with the downloaded areas, so their tiles are asked for again. */
  revision: number
  hasAreas: boolean
}

/** Zoom levels in the overview and in an area; the same as in `gcs-maps`. */
const OVERVIEW_MAX_ZOOM = 5
const AREA_MAX_ZOOM = 15

/** Needs no translation: the licence and the publisher ask for these names. */
const ATTRIBUTION = '© OpenStreetMap contributors, Protomaps, ESA WorldCover'

/** The app's own font. Without a `glyphs` URL MapLibre draws labels from it. */
const FONT = 'Inter Variable'
/** One letter from each part of the font that street and place names need. */
const FONT_SAMPLE = 'aěαжế'

/** Icons would need a sprite; house numbers and one-way arrows only add clutter. */
const LEFT_OUT = new Set(['background', 'pois', 'roads_shields', 'roads_oneway', 'address_label'])
const UNDER_RASTER = new Set([
  'earth',
  'landcover',
  'water',
  'water_river',
  'roads_major',
  'roads_highway',
  'boundaries_country',
])

const LABEL: ExpressionSpecification = ['coalesce', ['get', 'name:en'], ['get', 'name']]

export const isOfflineLayer = (id: string) => id.startsWith(PREFIX)

/** The layers, bottom first; ids and order are the same for both themes. */
export function offlineLayers(theme: 'light' | 'dark'): LayerSpecification[] {
  return layers(OFFLINE_SOURCE, namedFlavor(theme), { lang: 'en' })
    .filter((layer) => !LEFT_OUT.has(layer.id))
    .map((layer) => {
      const id = PREFIX + layer.id
      if (layer.type !== 'symbol') return { ...layer, id } as LayerSpecification
      const layout = Object.fromEntries(
        Object.entries(layer.layout ?? {}).filter(([name]) => !name.startsWith('icon-')),
      )
      return {
        ...layer,
        id,
        layout: { ...layout, 'text-font': [FONT], 'text-field': LABEL },
      } as LayerSpecification
    })
}

const visibility = (id: string, mode: OfflineMode) =>
  mode === 'full' || (mode === 'under' && UNDER_RASTER.has(id.slice(PREFIX.length))) ? 'visible' : 'none'

/** Loads the label font's parts; a letter drawn too early would keep a fallback font. */
export async function loadLabelFont(): Promise<void> {
  try {
    await document.fonts?.load(`24px '${FONT}'`, FONT_SAMPLE)
  } catch (error) {
    console.warn('Map label font', error)
  }
}

const drawn = new WeakMap<MapLibreMap, OfflineMapState>()

/** Brings the map to `state`, changing only what differs from the last call. */
export function applyOfflineMap(map: MapLibreMap, state: OfflineMapState) {
  const before = drawn.get(map)
  drawn.set(map, state)
  if (before?.revision !== state.revision || before.hasAreas !== state.hasAreas) {
    build(map, state)
    return
  }
  if (before.theme !== state.theme) {
    for (const layer of offlineLayers(state.theme)) {
      for (const [name, value] of Object.entries(layer.paint ?? {})) {
        map.setPaintProperty(layer.id, name as never, value as never)
      }
    }
  }
  if (before.mode !== state.mode) {
    for (const layer of offlineLayers(state.theme)) {
      map.setLayoutProperty(layer.id, 'visibility', visibility(layer.id, state.mode))
    }
  }
}

function build(map: MapLibreMap, state: OfflineMapState) {
  const list = offlineLayers(state.theme)
  for (const { id } of list) if (map.getLayer(id)) map.removeLayer(id)
  if (map.getSource(OFFLINE_SOURCE)) map.removeSource(OFFLINE_SOURCE)
  map.addSource(OFFLINE_SOURCE, {
    type: 'vector',
    tiles: [`${tileUrl(OFFLINE_SOURCE)}?v=${state.revision}`],
    // Without areas nothing is asked for that cannot be there.
    maxzoom: state.hasAreas ? AREA_MAX_ZOOM : OVERVIEW_MAX_ZOOM,
    // Outside the areas (404) the overview is drawn enlarged.
    sparse: true,
    attribution: ATTRIBUTION,
  })
  const above = map.getLayersOrder().find((id) => id !== 'background' && !isOfflineLayer(id))
  for (const layer of list) {
    map.addLayer(
      { ...layer, layout: { ...layer.layout, visibility: visibility(layer.id, state.mode) } } as never,
      above,
    )
  }
}
