<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Marker, type CameraOptions, type GeoJSONSource, type Map as MapLibreMap } from 'maplibre-gl'
import { Route } from '@lucide/vue'
import { IconButton } from '@/ui'
import { MAP_KEY } from '@/app/mapContext'
import { tokenColor } from '@/app/mapStyle'
import { useLogViewStore } from '@/stores/logView'
import { useSettingsStore } from '@/stores/settings'
import { positionAt, trackBounds, trackShape } from './logData'

/**
 * The logged flight on the shared map: the track and the vehicle at the
 * replay time. Labelled "Log", so it can't be taken for a live vehicle. The
 * map returns to where it was when the log is left.
 */
const { t } = useI18n()
const map = inject(MAP_KEY, ref(null))
const view = useLogViewStore()
const settings = useSettingsStore()

const ID = 'log-track'
const FIT_PADDING_PX = 48
/** A hover in one place would otherwise zoom to a few centimetres. */
const FIT_MAX_ZOOM = 18
const FIT_MS = 400

const track = computed(() => view.log?.summary.track ?? [])
const bounds = computed(() => trackBounds(track.value))
const here = computed(() => positionAt(track.value, view.time))

const ARROW_SVG =
  '<svg viewBox="-16 -16 32 32" width="36" height="36" aria-hidden="true"><path d="M0 -13 L9 11 L0 6 L-9 11 Z" fill="var(--chart-2)" stroke="var(--surface)" stroke-width="2" stroke-linejoin="round"/></svg>'

/** Without a heading an arrow would point somewhere all the same. */
const DOT_SVG =
  '<svg viewBox="-16 -16 32 32" width="36" height="36" aria-hidden="true"><circle r="7" fill="var(--chart-2)" stroke="var(--surface)" stroke-width="2"/></svg>'
const STALE_OPACITY = '0.45'

let marker: Marker | null = null
let camera: CameraOptions | null = null
let left = false

function draw(m: MapLibreMap) {
  const source = m.getSource(ID) as GeoJSONSource | undefined
  if (source) {
    source.setData(trackShape(track.value))
    return
  }
  m.addSource(ID, { type: 'geojson', data: trackShape(track.value) })
  m.addLayer({
    id: ID,
    type: 'line',
    source: ID,
    paint: { 'line-color': tokenColor('--chart-2', '#f47230'), 'line-width': 2.5 },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
}

function fit(duration: number) {
  if (!map.value || !bounds.value) return
  map.value.fitBounds(bounds.value, { padding: FIT_PADDING_PX, maxZoom: FIT_MAX_ZOOM, duration })
}

watch(
  [map, track],
  async ([m]) => {
    if (!m || !view.log) return
    camera ??= { center: m.getCenter(), zoom: m.getZoom(), bearing: m.getBearing(), pitch: m.getPitch() }
    draw(m)
    // The map's cell has just changed size with the view.
    await nextTick()
    if (left) return
    m.resize()
    fit(0)
  },
  { immediate: true },
)

watch(
  [map, here],
  ([m, p]) => {
    if (!m || !p) {
      marker?.remove()
      marker = null
      return
    }
    const at: [number, number] = [p.lon_deg, p.lat_deg]
    if (!marker) {
      const element = document.createElement('div')
      element.dataset.testid = 'log-marker'
      marker = new Marker({ element, rotationAlignment: 'map', pitchAlignment: 'map' }).setLngLat(at).addTo(m)
    } else marker.setLngLat(at)
    const shape = p.yaw_deg === null ? 'dot' : 'arrow'
    const element = marker.getElement()
    if (element.dataset.shape !== shape) {
      element.dataset.shape = shape
      element.innerHTML = shape === 'dot' ? DOT_SVG : ARROW_SVG
    }
    element.style.opacity = p.stale ? STALE_OPACITY : '1'
    marker.setRotation(p.yaw_deg ?? 0)
    // While playing, a vehicle that flies off the map takes it along.
    if (view.playing && !m.getBounds().contains(at) && !m.isMoving()) m.panTo(at, { duration: FIT_MS })
  },
  { immediate: true },
)

watch(
  () => settings.effectiveTheme,
  async () => {
    await nextTick()
    if (map.value?.getLayer(ID)) {
      map.value.setPaintProperty(ID, 'line-color', tokenColor('--chart-2', '#f47230'))
    }
  },
)

onBeforeUnmount(() => {
  left = true
  marker?.remove()
  const m = map.value
  if (!m) return
  if (m.getLayer(ID)) m.removeLayer(ID)
  if (m.getSource(ID)) m.removeSource(ID)
  if (camera) m.jumpTo(camera)
})
</script>

<template>
  <!-- On a narrow map, below the note about the base map. -->
  <div class="pointer-events-none absolute inset-x-0 top-14 z-[1] flex justify-center xl:top-3">
    <span
      class="rounded-pill bg-glass px-3 py-1.5 text-label font-semibold shadow-sm backdrop-blur-md"
      data-testid="log-map-badge"
    >
      {{ bounds ? t('logs.view.badge') : t('logs.view.noTrack') }}
    </span>
  </div>
  <Teleport to="#map-controls" defer>
    <IconButton
      v-if="bounds"
      :label="t('logs.view.fit')"
      variant="secondary"
      class="bg-glass shadow-sm backdrop-blur-md"
      data-testid="log-fit"
      @click="fit(FIT_MS)"
    >
      <Route class="size-5" aria-hidden="true" />
    </IconButton>
  </Teleport>
</template>
