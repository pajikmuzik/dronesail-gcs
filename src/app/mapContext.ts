import type { InjectionKey, ShallowRef } from 'vue'
import type { Map as MapLibreMap } from 'maplibre-gl'

/**
 * The one MapLibre instance, provided by MapRegion as soon as sources and
 * layers can be added to it (not `isStyleLoaded()`, which is also false
 * whenever tiles load). Live and Plan features add their own; they never
 * create a map.
 */
export const MAP_KEY: InjectionKey<ShallowRef<MapLibreMap | null>> = Symbol('gcs-map')
