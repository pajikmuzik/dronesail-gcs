import type { Map as MapLibreMap } from 'maplibre-gl'
import type { CustomTileSource, MapLayer } from '@/services/gcsApi'
import { tileUrl } from '@/services/gcsApi'
import { isOfflineLayer } from './offlineMap'

/** Ids of the raster base map in the MapLibre style. */
export const BASEMAP_SOURCE = 'basemap'
export const BASEMAP_LAYER = 'basemap'

export interface BasemapSpec {
  /** Proxy source id (see `src-tauri/src/tiles.rs`). */
  source: string
  maxzoom: number
  attribution: string
  /** Changes when the upstream changes, so neither MapLibre nor the webview reuse old tiles. */
  version: string
}

/**
 * The raster source for a layer choice; `null` for the offline vector map and
 * the plain background. Attribution texts are required by the sources' licences
 * (ADR 0003) and are not translated.
 */
export function basemapSpec(layer: MapLayer, custom: CustomTileSource | null): BasemapSpec | null {
  switch (layer) {
    case 'osm':
      // OSM tile usage policy: visible attribution, tiles only as viewed.
      return { source: 'osm', maxzoom: 19, attribution: '© OpenStreetMap contributors', version: '1' }
    case 'sentinel2016':
      return {
        source: 's2-2016',
        maxzoom: 14,
        attribution:
          'Sentinel-2 cloudless 2016 by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2016)',
        version: '1',
      }
    case 'custom':
      return custom
        ? {
            source: 'custom',
            maxzoom: custom.max_zoom,
            attribution: custom.attribution,
            version: hash(custom.url_template),
          }
        : null
    case 'offline':
    case 'plain':
      return null
  }
}

/**
 * Puts the raster base map under everything but the offline map, which fills
 * the places where tiles are missing.
 */
export function applyBasemap(map: MapLibreMap, spec: BasemapSpec | null) {
  if (map.getLayer(BASEMAP_LAYER)) map.removeLayer(BASEMAP_LAYER)
  if (map.getSource(BASEMAP_SOURCE)) map.removeSource(BASEMAP_SOURCE)
  if (!spec) return
  map.addSource(BASEMAP_SOURCE, {
    type: 'raster',
    tiles: [`${tileUrl(spec.source)}?v=${spec.version}`],
    tileSize: 256,
    maxzoom: spec.maxzoom,
    attribution: spec.attribution,
  })
  const above = map.getLayersOrder().find((id) => id !== 'background' && !isOfflineLayer(id))
  map.addLayer({ id: BASEMAP_LAYER, type: 'raster', source: BASEMAP_SOURCE }, above)
}

/** A short, stable hash (FNV-1a, 32 bit) for cache-busting. */
function hash(text: string): string {
  let h = 0x811c9dc5
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i)
    h = Math.imul(h, 0x01000193) >>> 0
  }
  return h.toString(16)
}
