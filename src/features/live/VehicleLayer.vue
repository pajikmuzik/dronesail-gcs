<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Marker, type GeoJSONSource, type Map as MapLibreMap } from 'maplibre-gl'
import { Crosshair } from '@lucide/vue'
import { IconButton } from '@/ui'
import { MAP_KEY } from '@/app/mapContext'
import { tokenColor } from '@/app/mapStyle'
import { useGcsStore } from '@/stores/gcs'
import { RAD_TO_DEG } from './hudMath'
import { useAttitudeFrames } from './useAttitudeFrames'
import { Track } from './track'

/**
 * Vehicle on the shared map: a heading arrow, the flight track, home and the
 * guided target. Mounted with the map, so it shows in Live and Plan alike.
 * The arrow turns with the attitude stream; positions follow the 4 Hz
 * snapshot. `hidden` keeps the track but shows nothing, while a log or
 * the area screen has the map. `covered` keeps the track and leaves the map
 * alone, while Settings lie over it.
 */
const props = defineProps<{ hidden?: boolean; covered?: boolean }>()
const { t } = useI18n()
const map = inject(MAP_KEY, ref(null))
const gcs = useGcsStore()

const TRACK_SOURCE = 'vehicle-track'
const TRACK_LAYER = 'vehicle-track'
/** Zoom used when the map first jumps to a vehicle. */
const VEHICLE_ZOOM = 17
/** Follow mode leaves the map alone while the vehicle is this close to its middle. */
const FOLLOW_MIN_PX = 1
/** Follow mode pans this smoothly (ms). */
const FOLLOW_EASE_MS = 250

const vehicle = computed(() => gcs.activeVehicle)
const position = computed(() => vehicle.value?.telemetry.position ?? null)
const home = computed(() => vehicle.value?.telemetry.home ?? null)
const target = computed(() => vehicle.value?.telemetry.guided_target ?? null)
const follow = ref(false)

const track = new Track()
let vehicleMarker: Marker | null = null
let homeMarker: Marker | null = null
let targetMarker: Marker | null = null
let centred = false
let trackShown = true
let shownYaw = Number.NaN
let dragHooked = false

function element(className: string, html: string): HTMLElement {
  const el = document.createElement('div')
  el.className = className
  el.innerHTML = html
  return el
}

const ARROW_SVG =
  '<svg viewBox="-16 -16 32 32" width="36" height="36" aria-hidden="true"><path d="M0 -13 L9 11 L0 6 L-9 11 Z" fill="var(--accent)" stroke="var(--surface)" stroke-width="2" stroke-linejoin="round"/></svg>'
const TARGET_SVG =
  '<svg viewBox="-12 -12 24 24" width="28" height="28" aria-hidden="true"><circle r="9" fill="none" stroke="var(--accent)" stroke-width="2.5"/><circle r="2.5" fill="var(--accent)"/></svg>'

function ensureLayers(m: MapLibreMap) {
  if (!m.getSource(TRACK_SOURCE)) {
    m.addSource(TRACK_SOURCE, { type: 'geojson', data: track.geojson() })
  }
  if (!m.getLayer(TRACK_LAYER)) {
    m.addLayer({
      id: TRACK_LAYER,
      type: 'line',
      source: TRACK_SOURCE,
      paint: { 'line-color': tokenColor('--accent', '#2f62f5'), 'line-width': 2.5, 'line-opacity': 0.8 },
      layout: { 'line-cap': 'round', 'line-join': 'round' },
    })
  }
  showOrHide(m)
}

/** The class hides the markers, also those made while it is set. */
function showOrHide(m: MapLibreMap) {
  m.getContainer().classList.toggle('vehicle-hidden', props.hidden)
  if (m.getLayer(TRACK_LAYER)) {
    m.setLayoutProperty(TRACK_LAYER, 'visibility', props.hidden ? 'none' : 'visible')
  }
}
watch(
  () => props.hidden,
  () => map.value && showOrHide(map.value),
)

function updateTrack(m: MapLibreMap) {
  trackShown = true
  ;(m.getSource(TRACK_SOURCE) as GeoJSONSource | undefined)?.setData(track.geojson())
}

const { request: turnArrow } = useAttitudeFrames(
  (a) => {
    if (!a || !vehicleMarker) return
    const yaw = a.yaw * RAD_TO_DEG
    if (Math.abs(yaw - shownYaw) < 0.5) return
    vehicleMarker.setRotation(yaw)
    shownYaw = yaw
  },
  () => props.hidden || props.covered,
)

/** Every move of the map draws all of it again, so a parked vehicle must cause none. */
function offCentre(m: MapLibreMap, lngLat: [number, number]): boolean {
  return m.project(lngLat).dist(m.project(m.getCenter())) >= FOLLOW_MIN_PX
}

watch(
  [map, position, () => vehicle.value?.stale, () => props.covered],
  ([m, pos, stale, covered]) => {
    if (!m) return
    if (!dragHooked) {
      dragHooked = true
      // Panning by hand means the pilot wants to look elsewhere.
      m.on('dragstart', () => {
        // In the log view the map shows another flight.
        if (!props.hidden) follow.value = false
      })
    }
    ensureLayers(m)
    if (!pos || pos.lat_deg === null || pos.lon_deg === null) {
      vehicleMarker?.remove()
      vehicleMarker = null
      return
    }
    const lngLat: [number, number] = [pos.lon_deg, pos.lat_deg]
    if (track.add(lngLat[0], lngLat[1])) trackShown = false
    if (covered) return
    if (!vehicleMarker) {
      vehicleMarker = new Marker({
        element: element('vehicle-marker', ARROW_SVG),
        rotationAlignment: 'map',
        pitchAlignment: 'map',
      })
        .setLngLat(lngLat)
        .addTo(m)
      shownYaw = Number.NaN
    } else {
      vehicleMarker.setLngLat(lngLat)
    }
    vehicleMarker.getElement().style.opacity = stale ? '0.45' : '1'
    turnArrow()
    if (!trackShown) updateTrack(m)
    if (props.hidden) return
    if (!centred) {
      centred = true
      m.jumpTo({ center: lngLat, zoom: Math.max(m.getZoom(), VEHICLE_ZOOM) })
    } else if (follow.value && offCentre(m, lngLat)) {
      m.easeTo({ center: lngLat, duration: FOLLOW_EASE_MS })
    }
  },
  { immediate: true },
)

function placeMarker(
  existing: Marker | null,
  m: MapLibreMap | null,
  lngLat: [number, number] | null,
  make: () => Marker,
) {
  if (!m || !lngLat) {
    existing?.remove()
    return null
  }
  // MapLibre needs the position before addTo().
  if (existing) return existing.setLngLat(lngLat)
  return make().setLngLat(lngLat).addTo(m)
}

watch(
  [map, home],
  ([m, h]) => {
    const lngLat =
      h && h.lat_deg !== null && h.lon_deg !== null ? ([h.lon_deg, h.lat_deg] as [number, number]) : null
    homeMarker = placeMarker(homeMarker, m, lngLat, () => {
      const el = element('home-marker', '')
      el.textContent = t('map.homeLetter')
      el.title = t('map.home')
      return new Marker({ element: el })
    })
  },
  { immediate: true },
)

watch(
  [map, target],
  ([m, g]) => {
    const lngLat =
      g && g.lat_deg !== null && g.lon_deg !== null ? ([g.lon_deg, g.lat_deg] as [number, number]) : null
    targetMarker = placeMarker(targetMarker, m, lngLat, () => {
      const el = element('target-marker', TARGET_SVG)
      el.title = t('map.guidedTarget')
      return new Marker({ element: el })
    })
  },
  { immediate: true },
)

// A different vehicle (or none): start a fresh track and re-centre.
watch(
  () => vehicle.value?.system_id ?? null,
  () => {
    track.clear()
    centred = false
    if (map.value?.getSource(TRACK_SOURCE)) updateTrack(map.value)
  },
)

function toggleFollow() {
  follow.value = !follow.value
  const pos = position.value
  if (follow.value && pos && pos.lat_deg !== null && pos.lon_deg !== null) {
    map.value?.easeTo({ center: [pos.lon_deg, pos.lat_deg], duration: FOLLOW_EASE_MS })
  }
}

onBeforeUnmount(() => {
  vehicleMarker?.remove()
  homeMarker?.remove()
  targetMarker?.remove()
})
</script>

<template>
  <Teleport to="#map-controls" defer>
    <IconButton
      v-if="!hidden"
      :label="t('map.follow')"
      variant="secondary"
      :pressed="follow"
      class="bg-glass shadow-sm backdrop-blur-md"
      :class="{ 'pointer-events-none opacity-50': !position }"
      data-testid="follow-button"
      @click="toggleFollow"
    >
      <Crosshair class="size-5" aria-hidden="true" />
    </IconButton>
  </Teleport>
</template>

<style>
.vehicle-hidden :is(.vehicle-marker, .home-marker, .target-marker) {
  display: none;
}
.vehicle-marker {
  filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.4));
}
.home-marker {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 999px;
  background: var(--surface);
  color: var(--fg);
  font: 700 12px/1 var(--ff-sans);
  box-shadow:
    0 0 0 2px var(--ok),
    0 1px 3px rgb(0 0 0 / 0.35);
}
.target-marker {
  filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.35));
}
</style>
