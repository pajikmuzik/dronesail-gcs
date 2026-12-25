<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, provide, ref, shallowRef, watch } from 'vue'
import { AttributionControl, Map as MapLibreMap } from 'maplibre-gl'
import { useI18n } from 'vue-i18n'
import { StateView } from '@/ui'
import { useOfflineMapsStore } from '@/stores/offlineMaps'
import { useSettingsStore } from '@/stores/settings'
import { isTauri } from '@/services/tauri'
import { MAP_KEY } from './mapContext'
import { configureMapLibre } from './maplibre'
import { emptyStyle, tokenColor } from './mapStyle'
import { applyBasemap, basemapSpec } from './basemap'
import { applyOfflineMap, loadLabelFont, type OfflineMapState } from './offlineMap'
import { markMap } from './startMarks'
import MapLayerSwitcher from './MapLayerSwitcher.vue'

/**
 * The single, persistent map. It is created once when the shell mounts and
 * is never re-created when switching Live / Plan / Settings; it only resizes
 * with its grid cell. Its tiles come from the Rust tile proxy (`tile://`):
 * raster base maps through a cache on disk, and the offline map below them.
 */
const { t } = useI18n()
const settings = useSettingsStore()
const offline = useOfflineMapsStore()
const container = ref<HTMLDivElement | null>(null)
/** Set once sources and layers can be added. */
const map = shallowRef<MapLibreMap | null>(null)
const failed = ref(false)
let created: MapLibreMap | null = null
let resizeObserver: ResizeObserver | null = null

provide(MAP_KEY, map)

/** Default view until a vehicle reports a position: the whole world. */
const DEFAULT_CENTER: [number, number] = [10, 25]
const DEFAULT_ZOOM = 1.5

const layer = computed(() => settings.settings.map_layer)
const basemap = computed(() =>
  // Outside the desktop app there is no tile proxy: keep the plain background.
  isTauri() ? basemapSpec(layer.value, settings.settings.map_custom_source) : null,
)
/** Any saved setting makes a new object; only a real change may reload the tiles. */
const basemapKey = computed(() => JSON.stringify(basemap.value))
const offlineMap = computed<OfflineMapState>(() => ({
  mode: !isTauri() ? 'off' : layer.value === 'offline' ? 'full' : basemap.value ? 'under' : 'off',
  theme: settings.effectiveTheme,
  revision: offline.maps.revision,
  hasAreas: offline.maps.areas.length > 0,
}))
const plain = computed(() => offlineMap.value.mode === 'off')

onMounted(() => {
  if (!container.value) return
  try {
    configureMapLibre()
    const font = loadLabelFont()
    const m = new MapLibreMap({
      container: container.value,
      style: emptyStyle(),
      center: DEFAULT_CENTER,
      zoom: DEFAULT_ZOOM,
      attributionControl: false,
      dragRotate: true,
      pitchWithRotate: false,
    })
    // Never collapsed: the OSM policy forbids hiding attribution behind a toggle.
    m.addControl(new AttributionControl({ compact: false }), 'bottom-right')
    m.once('style.load', async () => {
      await font
      // Closed meanwhile.
      if (created !== m) return
      applyOfflineMap(m, offlineMap.value)
      applyBasemap(m, basemap.value)
      map.value = m
      markMap(true)
    })
    created = m
  } catch (error) {
    // Typically: WebGL unavailable. Show it instead of a blank area.
    console.error('Map failed to start', error)
    failed.value = true
    markMap(false)
    return
  }
  resizeObserver = new ResizeObserver(() => created?.resize())
  resizeObserver.observe(container.value)
})

watch(basemapKey, () => map.value && applyBasemap(map.value, basemap.value))
watch(offlineMap, (state) => map.value && applyOfflineMap(map.value, state))

watch(
  () => settings.effectiveTheme,
  async () => {
    await nextTick()
    map.value?.setPaintProperty('background', 'background-color', tokenColor('--map-background', '#e4e7e4'))
  },
)

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  created?.remove()
  created = null
  map.value = null
})
</script>

<template>
  <div class="relative h-full w-full overflow-hidden rounded-md bg-[var(--map-background)] shadow-sm">
    <!-- MapLibre styles its container as position: relative, so it fills a
         positioned wrapper instead of being positioned itself. -->
    <div class="absolute inset-0">
      <div ref="container" class="h-full w-full" data-testid="map-canvas" />
    </div>
    <div v-if="failed" class="absolute inset-0 flex items-center justify-center">
      <StateView kind="error" :title="t('map.failedTitle')" :description="t('map.failedDescription')" />
    </div>
    <template v-else>
      <!-- Map features teleport their buttons here (#map-controls). -->
      <div
        id="map-controls"
        class="absolute top-3 right-3 z-[1] flex flex-col items-end gap-2"
        data-testid="map-controls"
      >
        <MapLayerSwitcher />
      </div>
      <div
        v-if="plain"
        class="pointer-events-none absolute top-3 left-3 inline-flex items-center rounded-pill bg-glass px-3 py-1.5 text-caption text-fg-muted shadow-sm backdrop-blur-md"
      >
        {{ t('map.noBaseMap') }}
      </div>
    </template>
    <slot />
  </div>
</template>
