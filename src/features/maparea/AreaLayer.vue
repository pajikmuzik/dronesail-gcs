<script setup lang="ts">
import { inject, nextTick, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { CameraOptions, GeoJSONSource, Map as MapLibreMap } from 'maplibre-gl'
import { MAP_KEY } from '@/app/mapContext'
import { tokenColor } from '@/app/mapStyle'
import { useOfflineMapsStore } from '@/stores/offlineMaps'
import { areaOutlines, boundsBetween } from './areaBounds'

/**
 * Marks an area to download: a fixed frame, and the map moves under it. The
 * areas already downloaded have a dashed outline. North stays up here, so that the
 * frame is a rectangle of latitude and longitude; the map returns to where
 * it was when the screen is left.
 */
const { t } = useI18n()
const map = inject(MAP_KEY, ref(null))
const offline = useOfflineMapsStore()
const frame = useTemplateRef<HTMLElement>('frame')

const ID = 'area-outlines'
/** Close to a vehicle the frame would hold only a street; this is about 30 km. */
const START_MAX_ZOOM = 11
let hooked: MapLibreMap | null = null
let camera: CameraOptions | null = null
let left = false

function measure() {
  if (!hooked || !frame.value) return
  const box = frame.value.getBoundingClientRect()
  const origin = hooked.getContainer().getBoundingClientRect()
  const at = (x: number, y: number) => hooked!.unproject([x - origin.left, y - origin.top])
  offline.frame = boundsBetween(at(box.left, box.top), at(box.right, box.bottom))
}

function turnable(m: MapLibreMap, on: boolean) {
  const what = on ? 'enable' : 'disable'
  m.dragRotate[what]()
  m.touchPitch[what]()
  m.keyboard[on ? 'enableRotation' : 'disableRotation']()
  m.touchZoomRotate[on ? 'enableRotation' : 'disableRotation']()
}

watch(
  map,
  async (m) => {
    if (!m || hooked) return
    hooked = m
    camera = { center: m.getCenter(), zoom: m.getZoom(), bearing: m.getBearing(), pitch: m.getPitch() }
    turnable(m, false)
    m.jumpTo({ bearing: 0, pitch: 0, zoom: Math.min(m.getZoom(), START_MAX_ZOOM) })
    const color = tokenColor('--accent', '#2f62f5')
    m.addSource(ID, { type: 'geojson', data: areaOutlines(offline.maps.areas) })
    m.addLayer({
      id: ID,
      type: 'line',
      source: ID,
      paint: { 'line-color': color, 'line-width': 2, 'line-dasharray': [3, 2] },
    })
    m.on('moveend', measure)
    // The map's cell has just changed size with the view.
    await nextTick()
    if (left) return
    m.resize()
    measure()
  },
  { immediate: true },
)

watch(
  () => offline.maps.areas,
  (areas) => (hooked?.getSource(ID) as GeoJSONSource | undefined)?.setData(areaOutlines(areas)),
)

onBeforeUnmount(() => {
  left = true
  offline.frame = null
  const m = hooked
  if (!m) return
  m.off('moveend', measure)
  if (m.getLayer(ID)) m.removeLayer(ID)
  if (m.getSource(ID)) m.removeSource(ID)
  turnable(m, true)
  if (camera) m.jumpTo(camera)
})
</script>

<template>
  <!-- Clear of the map's buttons, the attribution and the dock. The shadow
       dims what will not be downloaded. -->
  <div
    ref="frame"
    class="pointer-events-none absolute inset-x-16 top-16 bottom-28 rounded-sm shadow-[0_0_0_200vmax_rgb(0_0_0/0.35)] outline-2 outline-accent"
    data-testid="area-frame"
  />
  <div class="pointer-events-none absolute inset-x-16 top-3 flex justify-center">
    <span class="rounded-pill bg-glass px-3 py-1.5 text-label font-semibold shadow-sm backdrop-blur-md">
      {{ t('offlineMaps.area.badge') }}
    </span>
  </div>
</template>
