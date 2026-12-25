import { describe, expect, it } from 'vitest'
import type { Map as MapLibreMap } from 'maplibre-gl'
import { validateStyleMin } from '@maplibre/maplibre-gl-style-spec'
import { FakeMap } from '@/test/fakeMap'
import { applyBasemap, basemapSpec } from './basemap'
import {
  applyOfflineMap,
  isOfflineLayer,
  OFFLINE_SOURCE,
  offlineLayers,
  type OfflineMapState,
} from './offlineMap'

const state = (patch: Partial<OfflineMapState> = {}): OfflineMapState => ({
  mode: 'full',
  theme: 'light',
  revision: 1,
  hasAreas: false,
  ...patch,
})
const real = (map: FakeMap) => map as unknown as MapLibreMap
const visible = (map: FakeMap) =>
  [...map.layers.entries()]
    .filter(([id]) => isOfflineLayer(id))
    .filter(([, l]) => (l.visibility ?? (l.layout as { visibility: string }).visibility) === 'visible')
    .map(([id]) => id)

describe('offlineLayers', () => {
  it('is a valid style in both themes, with the same layers and no icons or fonts from the web', () => {
    const [light, dark] = [offlineLayers('light'), offlineLayers('dark')]
    expect(light.map((l) => l.id)).toEqual(dark.map((l) => l.id))
    for (const layers of [light, dark]) {
      const style = {
        version: 8 as const,
        sources: { [OFFLINE_SOURCE]: { type: 'vector' as const, tiles: ['tile://x/{z}/{x}/{y}'] } },
        layers,
      }
      // Labels are drawn from the app's own font, so there is no `glyphs` address.
      const errors = validateStyleMin({ ...style, glyphs: 'x/{fontstack}/{range}' })
      expect(errors.map((e) => e.message)).toEqual([])
      for (const layer of layers) {
        if (layer.type !== 'symbol') continue
        expect(layer.layout?.['text-font']).toEqual(['Inter Variable'])
        expect(Object.keys(layer.layout ?? {}).filter((k) => k.startsWith('icon-'))).toEqual([])
      }
    }
  })
})

describe('applyOfflineMap', () => {
  it('stays below the base map, which stays below everything else', () => {
    const map = new FakeMap()
    map.addLayer({ id: 'background' })
    map.addLayer({ id: 'mission' })
    applyOfflineMap(real(map), state({ mode: 'under' }))
    applyBasemap(real(map), basemapSpec('osm', null))
    // A downloaded area builds the offline layers again.
    applyOfflineMap(real(map), state({ mode: 'under', revision: 2, hasAreas: true }))
    const order = map.getLayersOrder()
    expect(order[0]).toBe('background')
    expect(order.slice(-2)).toEqual(['basemap', 'mission'])
    expect(order.slice(1, -2).every(isOfflineLayer)).toBe(true)
  })

  it('shows everything as the base map, only a few shapes under another, and nothing when off', () => {
    const map = new FakeMap()
    applyOfflineMap(real(map), state())
    const all = visible(map).length
    expect(all).toBe(offlineLayers('light').length)
    applyOfflineMap(real(map), state({ mode: 'under' }))
    const under = visible(map)
    expect(under).toContain('offline-water')
    expect(under.length).toBeLessThan(10)
    expect(under.some((id) => id.includes('label'))).toBe(false)
    applyOfflineMap(real(map), state({ mode: 'off' }))
    expect(visible(map)).toEqual([])
  })

  it('recolours for the other theme without loading the tiles again', () => {
    const map = new FakeMap()
    applyOfflineMap(real(map), state())
    const source = map.getSource(OFFLINE_SOURCE)
    applyOfflineMap(real(map), state({ theme: 'dark' }))
    expect(map.getSource(OFFLINE_SOURCE)).toBe(source)
    expect(map.paint.some(([id, name]) => id === 'offline-water' && name === 'fill-color')).toBe(true)
    applyOfflineMap(real(map), state({ theme: 'dark', revision: 2 }))
    expect(map.getSource(OFFLINE_SOURCE)).not.toBe(source)
  })
})
