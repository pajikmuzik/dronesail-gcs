<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Marker, type Map as MapLibreMap, type MapMouseEvent, type MapTouchEvent } from 'maplibre-gl'
import { Navigation, X } from '@lucide/vue'
import { MAP_KEY } from '@/app/mapContext'
import { useGcsStore } from '@/stores/gcs'
import { useFlightStore } from '@/stores/flight'
import { useSettingsStore } from '@/stores/settings'
import { useUnits } from '@/composables/useUnits'
import { actionsFor } from './vehicleActions'

/**
 * Live map context menu: right-click, or long-press on touch. A plain click
 * or tap never commands the vehicle (M2 decision). "Fly here" sends a guided
 * reposition at the altitude the vehicle already targets, or its current
 * altitude, or the takeoff altitude, in that order.
 */
const { t } = useI18n()
const map = inject(MAP_KEY, ref(null))
const gcs = useGcsStore()
const flight = useFlightStore()
const settings = useSettingsStore()
const units = useUnits()

/** Touch must stay this long and this still to count as a long-press. */
const LONG_PRESS_MS = 550
const LONG_PRESS_SLOP_PX = 10

const menu = ref<{ x: number; y: number; lat: number; lon: number } | null>(null)
let pin: Marker | null = null
let pressTimer: ReturnType<typeof setTimeout> | null = null
let pressStart: { x: number; y: number } | null = null
let hooked: MapLibreMap | null = null

const vehicle = computed(() => gcs.activeVehicle)
const altitudeM = computed(() => {
  const tm = vehicle.value?.telemetry
  return tm?.guided_target?.alt_rel_m ?? tm?.position?.alt_rel_m ?? settings.settings.takeoff_alt_m ?? null
})
const altitude = computed(() => units.altitude(altitudeM.value))

/** Why "Fly here" is unavailable, or `null` when it can be sent. */
const blocked = computed<string | null>(() => {
  const v = vehicle.value
  if (!v) return t('flight.unavailable.no_vehicle')
  if (v.stale) return t('flight.unavailable.no_link')
  if (!actionsFor(v.class).flyTo) return t('flight.unavailable.not_supported')
  if (!v.armed) return t('flight.unavailable.not_armed')
  if (altitudeM.value === null) return t('flight.unavailable.no_position')
  return null
})

function open(lngLat: { lat: number; lng: number }, point: { x: number; y: number }, m: MapLibreMap) {
  menu.value = { x: point.x, y: point.y, lat: lngLat.lat, lon: lngLat.lng }
  const el = document.createElement('div')
  el.className = 'fly-pin'
  pin?.remove()
  pin = new Marker({ element: el }).setLngLat(lngLat).addTo(m)
}

function close() {
  menu.value = null
  pin?.remove()
  pin = null
}

function cancelPress() {
  if (pressTimer !== null) clearTimeout(pressTimer)
  pressTimer = null
  pressStart = null
}

function onContextMenu(e: MapMouseEvent) {
  e.preventDefault()
  open(e.lngLat, e.point, e.target)
}
function onTouchStart(e: MapTouchEvent) {
  cancelPress()
  if (e.points.length !== 1) return
  pressStart = { x: e.point.x, y: e.point.y }
  const lngLat = e.lngLat
  const point = e.point
  pressTimer = setTimeout(() => {
    pressTimer = null
    open(lngLat, point, e.target)
  }, LONG_PRESS_MS)
}
function onTouchMove(e: MapTouchEvent) {
  if (!pressStart) return
  if (
    e.points.length !== 1 ||
    Math.hypot(e.point.x - pressStart.x, e.point.y - pressStart.y) > LONG_PRESS_SLOP_PX
  ) {
    cancelPress()
  }
}

function hook(m: MapLibreMap) {
  m.on('contextmenu', onContextMenu)
  m.on('touchstart', onTouchStart)
  m.on('touchmove', onTouchMove)
  m.on('touchend', cancelPress)
  m.on('touchcancel', cancelPress)
  m.on('movestart', close)
  hooked = m
}
function unhook() {
  const m = hooked
  if (!m) return
  m.off('contextmenu', onContextMenu)
  m.off('touchstart', onTouchStart)
  m.off('touchmove', onTouchMove)
  m.off('touchend', cancelPress)
  m.off('touchcancel', cancelPress)
  m.off('movestart', close)
  hooked = null
}

watch(
  map,
  (m) => {
    unhook()
    if (m) hook(m)
  },
  { immediate: true },
)
// The place was picked for one vehicle: never send another one there.
watch(
  () => vehicle.value?.system_id,
  () => {
    cancelPress()
    close()
  },
)
onBeforeUnmount(() => {
  cancelPress()
  unhook()
  close()
})

async function flyHere() {
  const target = menu.value
  const v = vehicle.value
  close()
  const alt = altitudeM.value
  if (!target || !v || blocked.value || alt === null) return
  await flight.run(
    v.system_id,
    { kind: 'fly_to', lat_deg: target.lat, lon_deg: target.lon, alt_rel_m: alt },
    t('flight.action.flyTo'),
  )
}

/** Keeps the menu inside the map (the menu is about 15 rem × 8 rem). */
const style = computed(() => {
  if (!menu.value) return {}
  const container = map.value?.getContainer()
  const width = container?.clientWidth ?? 0
  const height = container?.clientHeight ?? 0
  const x = Math.min(menu.value.x + 8, Math.max(8, width - 248))
  const y = Math.min(menu.value.y + 8, Math.max(8, height - 136))
  return { left: `${x}px`, top: `${y}px` }
})
</script>

<template>
  <div
    v-if="menu"
    class="absolute z-[2] flex w-60 flex-col gap-1 rounded-md bg-glass p-1.5 shadow-lg backdrop-blur-xl backdrop-saturate-150"
    :style="style"
    role="menu"
    :aria-label="t('map.menu.title')"
    data-testid="map-menu"
    @keydown.esc="close"
  >
    <div class="flex items-center justify-between gap-2 px-2 pt-1">
      <span class="tabular text-caption text-fg-muted [overflow-wrap:anywhere]">
        {{ t('map.menu.coordinates', { lat: menu.lat.toFixed(6), lon: menu.lon.toFixed(6) }) }}
      </span>
      <button
        type="button"
        class="-mr-1 inline-flex size-8 shrink-0 items-center justify-center rounded-sm text-fg-muted hover:bg-surface-2"
        :aria-label="t('common.close')"
        @click="close"
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </div>
    <button
      type="button"
      role="menuitem"
      class="grid min-h-hit grid-cols-[1.25rem_minmax(0,1fr)] items-center gap-2 rounded-sm px-2 py-1.5 text-left enabled:hover:bg-surface-2 disabled:cursor-not-allowed disabled:opacity-60"
      :disabled="blocked !== null || flight.pending.has('fly_to')"
      data-testid="fly-here"
      @click="flyHere"
    >
      <Navigation class="size-4 text-accent" aria-hidden="true" />
      <span class="flex min-w-0 flex-col">
        <span class="text-body-sm font-semibold">{{ t('map.menu.flyHere') }}</span>
        <span class="text-caption text-fg-muted [overflow-wrap:anywhere]">
          {{ blocked ?? t('map.menu.atAltitude', { alt: altitude.text, unit: altitude.unit }) }}
        </span>
      </span>
    </button>
  </div>
</template>

<style>
.fly-pin {
  width: 14px;
  height: 14px;
  border-radius: 999px;
  background: var(--accent);
  box-shadow:
    0 0 0 3px var(--surface),
    0 1px 4px rgb(0 0 0 / 0.4);
}
</style>
