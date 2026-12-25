<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Marker, type GeoJSONSource, type Map as MapLibreMap, type MapMouseEvent } from 'maplibre-gl'
import type { Feature, FeatureCollection, Geometry } from 'geojson'
import { MAP_KEY } from '@/app/mapContext'
import { tokenColor } from '@/app/mapStyle'
import type { MissionItem, MissionType } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { usePlanStore } from '@/stores/plan'
import { CMD } from './missionCommands'
import { fenceShapes, hasPoint, missionPath, type PlanItem } from './planModel'
import { offsetM, type LatLon } from './geo'
import { useMissionSync } from './useMissionSync'

/**
 * The plan on the shared map. In Plan it draws the edited mission, fence
 * and rally points: a click adds to the active list (or to the shape being
 * drawn), markers of the active list can be dragged and selected. In Live
 * it draws what the vehicle holds (as last read or written) and marks the
 * current mission item. `hidden` clears it all while something else has the map.
 */
const props = defineProps<{ hidden?: boolean }>()
const { t } = useI18n()
const map = inject(MAP_KEY, ref(null))
const route = useRoute()
const plan = usePlanStore()
const gcs = useGcsStore()

const SOURCE = 'plan-shapes'
const LAYERS = {
  fenceFill: 'plan-fence-fill',
  fenceLine: 'plan-fence-line',
  path: 'plan-path',
  pathReturn: 'plan-path-return',
  draft: 'plan-draft',
  survey: 'plan-survey',
} as const
/** Segments of a drawn fence circle. */
const CIRCLE_STEPS = 64

const editing = computed(() => route.meta.mode === 'plan')
const vehicle = computed(() => gcs.activeVehicle)
const currentSeq = computed(() => vehicle.value?.telemetry.mission?.seq ?? null)

interface Shown {
  type: MissionType
  /** Stable key per marker. */
  key: (item: PlanItem | MissionItem, index: number) => string
  items: (PlanItem | MissionItem)[]
}

/** The lists drawn now: the editor's in Plan, the vehicle's in Live. */
const shown = computed<Shown[]>(() => {
  const types: MissionType[] = ['mission', 'fence', 'rally']
  if (props.hidden) return types.map((type) => ({ type, key: String, items: [] }))
  if (editing.value) {
    return types.map((type) => ({
      type,
      key: (item) => `u${(item as PlanItem).uid}`,
      items: plan.doc[type],
    }))
  }
  return types.map((type) => ({
    type,
    key: (_item, index) => `${type}:${index}`,
    items: plan.vehicleList(type) ?? [],
  }))
})

/** The current item is shown when the drawn mission is the vehicle's. */
const showCurrent = computed(() => !editing.value || plan.matchesVehicle('mission') === true)

const ll = (i: MissionItem): [number, number] => [i.lon_deg, i.lat_deg]

function circle(center: LatLon, radiusM: number): [number, number][] {
  const ring: [number, number][] = []
  for (let k = 0; k <= CIRCLE_STEPS; k++) {
    const a = (k / CIRCLE_STEPS) * 2 * Math.PI
    const p = offsetM(center, radiusM * Math.cos(a), radiusM * Math.sin(a))
    ring.push([p.lon, p.lat])
  }
  return ring
}

const feature = (geometry: Geometry, properties: Record<string, unknown>): Feature => ({
  type: 'Feature',
  geometry,
  properties,
})

/** Lines and areas: the mission path, fence shapes, drafts. */
const shapes = computed<FeatureCollection>(() => {
  const features: Feature[] = []
  const dim = (type: MissionType) => editing.value && plan.activeList !== type

  const mission = shown.value[0]!.items
  const { path, back } = missionPath(mission)
  for (const [kind, items] of [
    ['path', path],
    ['return', back],
  ] as const) {
    if (items.length < 2) continue
    features.push(feature({ type: 'LineString', coordinates: items.map(ll) }, { kind, dim: dim('mission') }))
  }

  for (const shape of fenceShapes(shown.value[1]!.items as PlanItem[])) {
    if (shape.kind === 'return') continue
    const ring =
      shape.kind === 'polygon'
        ? [...shape.items.map(ll), ll(shape.items[0]!)]
        : circle({ lat: shape.item.lat_deg, lon: shape.item.lon_deg }, shape.item.param1 ?? 0)
    features.push(
      feature(
        { type: 'Polygon', coordinates: [ring] },
        { kind: 'fence', inclusion: shape.inclusion, dim: dim('fence') },
      ),
    )
  }

  if (editing.value && plan.draft.length > 0) {
    const coords = plan.draft.map((p) => [p.lon, p.lat] as [number, number])
    if (plan.draft.length > 2) coords.push(coords[0]!)
    features.push(feature({ type: 'LineString', coordinates: coords }, { kind: 'draft' }))
  }
  if (editing.value && plan.surveyPreview.length > 1) {
    const coords = plan.surveyPreview.map((p) => [p.lon, p.lat] as [number, number])
    features.push(feature({ type: 'LineString', coordinates: coords }, { kind: 'survey' }))
  }
  return { type: 'FeatureCollection', features }
})

function ensureLayers(m: MapLibreMap) {
  if (!m.getSource(SOURCE)) m.addSource(SOURCE, { type: 'geojson', data: shapes.value })
  const accent = tokenColor('--accent', '#2f62f5')
  const ok = tokenColor('--ok', '#1f9d55')
  const bad = tokenColor('--bad', '#d64545')
  const fenceColor = ['case', ['get', 'inclusion'], ok, bad]
  const dimmed = (on: number, off: number) => ['case', ['get', 'dim'], off, on]
  const add = (spec: Parameters<MapLibreMap['addLayer']>[0]) => {
    if (!m.getLayer(spec.id)) m.addLayer(spec)
  }
  add({
    id: LAYERS.fenceFill,
    type: 'fill',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'fence'],
    paint: { 'fill-color': fenceColor as never, 'fill-opacity': dimmed(0.08, 0.03) as never },
  })
  add({
    id: LAYERS.fenceLine,
    type: 'line',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'fence'],
    paint: {
      'line-color': fenceColor as never,
      'line-width': 1.5,
      'line-opacity': dimmed(0.8, 0.3) as never,
    },
  })
  add({
    id: LAYERS.path,
    type: 'line',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'path'],
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: { 'line-color': accent, 'line-width': 2, 'line-opacity': dimmed(0.85, 0.3) as never },
  })
  add({
    id: LAYERS.pathReturn,
    type: 'line',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'return'],
    paint: {
      'line-color': accent,
      'line-width': 1.5,
      'line-dasharray': [2, 2],
      'line-opacity': dimmed(0.6, 0.25) as never,
    },
  })
  add({
    id: LAYERS.draft,
    type: 'line',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'draft'],
    paint: { 'line-color': tokenColor('--warn', '#c98a00'), 'line-width': 1.5, 'line-dasharray': [2, 1.5] },
  })
  add({
    id: LAYERS.survey,
    type: 'line',
    source: SOURCE,
    filter: ['==', ['get', 'kind'], 'survey'],
    paint: { 'line-color': accent, 'line-width': 1.25, 'line-opacity': 0.7 },
  })
}

// ---- markers -----------------------------------------------------------

/** One marker on the map: a list item, a pin of a shape being drawn, or a "+" handle. */
interface Pin {
  key: string
  at: [number, number]
  className: string
  label: string
  title: string
  draggable: boolean
  /** Stacking: handles 0, items 1, selected or current 2, drawing pins 3. */
  layer: number
  select?: () => void
  dragStart?: () => void
  drag?: (at: LatLon) => void
}
interface Entry {
  marker: Marker
  pin: Pin
  dragging: boolean
}
const markers = new Map<string, Entry>()

function markerLabel(type: MissionType, item: MissionItem, index: number): string {
  if (type === 'mission') return index === 0 ? t('map.homeLetter') : String(index)
  if (type === 'rally') return t('plan.marker.rally')
  if (item.command === CMD.FENCE_RETURN_POINT) return t('plan.marker.fenceReturn')
  return ''
}

const isExclusion = (command: number) =>
  command === CMD.FENCE_POLYGON_EXCLUSION || command === CMD.FENCE_CIRCLE_EXCLUSION

function markerClass(type: MissionType, item: MissionItem, index: number, uid: number | null): string {
  const classes = ['plan-marker', `plan-marker--${type}`]
  if (type === 'mission' && index === 0) classes.push('plan-marker--home')
  if (type === 'fence') {
    if (item.command === CMD.FENCE_RETURN_POINT) classes.push('plan-marker--fence-return')
    else classes.push(isExclusion(item.command) ? 'plan-marker--keep-out' : 'plan-marker--keep-in')
  }
  if (editing.value) {
    if (plan.activeList !== type) classes.push('plan-marker--dim')
    if (uid !== null && uid === plan.selected) classes.push('plan-marker--selected')
  }
  if (type === 'mission' && showCurrent.value && index > 0 && index === currentSeq.value) {
    classes.push('plan-marker--current')
  }
  return classes.join(' ')
}

/** The fence polygon the selection belongs to, while editing the fence. */
const selectedPolygon = computed(() => {
  if (!editing.value || plan.activeList !== 'fence' || plan.tool !== 'point') return null
  const shape = fenceShapes(plan.doc.fence).find(
    (s) => s.kind === 'polygon' && s.items.some((v) => v.uid === plan.selected),
  )
  return shape?.kind === 'polygon' ? shape : null
})

const pins = computed<Pin[]>(() => {
  const out: Pin[] = []
  for (const list of shown.value) {
    const active = editing.value && plan.activeList === list.type
    list.items.forEach((item, index) => {
      if (!hasPoint(item)) return
      const uid = 'uid' in item ? item.uid : null
      const className = markerClass(list.type, item, index, uid)
      out.push({
        key: list.key(item, index),
        at: ll(item),
        className,
        label: markerLabel(list.type, item, index),
        title: list.type === 'mission' && index > 0 ? t('plan.marker.item', { seq: index }) : '',
        draggable: active && uid !== null,
        layer: /--(selected|current)/.test(className) ? 2 : 1,
        select: active && uid !== null ? () => plan.select(uid) : undefined,
        dragStart: () => {
          plan.beginDrag()
          if (uid !== null) plan.select(uid)
        },
        drag: (at) => uid !== null && plan.moveLive(uid, at, list.type),
      })
    })
  }

  // "+" handles halfway along each edge of the selected fence polygon.
  const polygon = selectedPolygon.value
  if (polygon) {
    const tone = polygon.inclusion ? 'plan-marker--keep-in' : 'plan-marker--keep-out'
    polygon.items.forEach((v, i) => {
      const w = polygon.items[(i + 1) % polygon.items.length]!
      out.push({
        key: `mid:${v.uid}`,
        at: [(v.lon_deg + w.lon_deg) / 2, (v.lat_deg + w.lat_deg) / 2],
        className: `plan-marker plan-marker--mid ${tone}`,
        label: '',
        title: t('plan.fence.addVertexHere'),
        draggable: false,
        layer: 0,
        select: () => plan.insertFenceVertex(v.uid),
      })
    })
  }

  // Pins of the polygon or survey area being drawn: drag to adjust.
  if (editing.value) {
    plan.draft.forEach((p, i) => {
      out.push({
        key: `draft:${i}`,
        at: [p.lon, p.lat],
        className: 'plan-marker plan-marker--draft',
        label: '',
        title: t('plan.marker.draftPoint', { n: i + 1 }),
        draggable: true,
        layer: 3,
        drag: (at) => plan.moveDraftPoint(i, at),
      })
    })
  }
  return out
})

function createMarker(m: MapLibreMap, pin: Pin): Entry {
  // MapLibre owns the outer element's transform and adds its own classes;
  // the outer element is the 44 px touch target, the look is on the inner one.
  const el = document.createElement('div')
  el.classList.add('plan-hit')
  el.appendChild(document.createElement('div'))
  const entry: Entry = { marker: new Marker({ element: el }), pin, dragging: false }
  el.addEventListener('click', (event) => {
    // A click on a marker must not also add a point where it sits.
    event.stopPropagation()
    if (editing.value) entry.pin.select?.()
  })
  entry.marker.on('dragstart', () => {
    entry.dragging = true
    entry.pin.dragStart?.()
  })
  entry.marker.on('drag', () => {
    const p = entry.marker.getLngLat()
    entry.pin.drag?.({ lat: p.lat, lon: p.lng })
  })
  entry.marker.on('dragend', () => (entry.dragging = false))
  markers.set(pin.key, entry)
  return entry
}

function syncMarkers(m: MapLibreMap) {
  const wanted = new Set<string>()
  for (const pin of pins.value) {
    wanted.add(pin.key)
    const entry = markers.get(pin.key) ?? createMarker(m, pin)
    entry.pin = pin
    const outer = entry.marker.getElement()
    const el = outer.firstElementChild as HTMLElement
    el.className = pin.className
    el.textContent = pin.label
    outer.title = pin.title
    outer.style.zIndex = String(pin.layer)
    outer.style.cursor = pin.select || pin.draggable ? 'pointer' : 'default'
    entry.marker.setDraggable(pin.draggable)
    if (!entry.dragging) entry.marker.setLngLat(pin.at)
    if (!outer.isConnected) entry.marker.addTo(m)
  }
  for (const [key, entry] of markers) {
    if (!wanted.has(key)) {
      entry.marker.remove()
      markers.delete(key)
    }
  }
}

function onMapClick(e: MapMouseEvent) {
  if (!editing.value || e.originalEvent.target !== map.value?.getCanvas()) return
  plan.mapClick({ lat: e.lngLat.lat, lon: e.lngLat.lng })
}

let hooked: MapLibreMap | null = null
function hook(m: MapLibreMap) {
  if (hooked === m) return
  hooked = m
  m.on('click', onMapClick)
}

function render() {
  const m = map.value
  if (!m) return
  hook(m)
  ensureLayers(m)
  ;(m.getSource(SOURCE) as GeoJSONSource | undefined)?.setData(shapes.value)
  syncMarkers(m)
}

watch([map, shapes, pins], render, { immediate: true })

watch(
  [map, editing],
  ([m, on]) => {
    m?.getCanvas().style.setProperty('cursor', on ? 'crosshair' : '')
  },
  { immediate: true },
)

// ---- the vehicle's mission, for Live -----------------------------------

useMissionSync()

onBeforeUnmount(() => {
  for (const entry of markers.values()) entry.marker.remove()
  markers.clear()
  hooked?.off('click', onMapClick)
  const m = map.value
  if (m?.getSource(SOURCE)) {
    for (const id of Object.values(LAYERS)) if (m.getLayer(id)) m.removeLayer(id)
    m.removeSource(SOURCE)
  }
})
</script>

<template>
  <span class="hidden" aria-hidden="true" />
</template>

<style>
/* The outer element is the touch target (44 px); the visual stays small. */
.plan-hit {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  touch-action: none;
}
.plan-marker {
  --ring: var(--surface);
  display: grid;
  place-items: center;
  box-sizing: border-box;
  min-width: 18px;
  height: 18px;
  padding: 0 4px;
  border-radius: 999px;
  background: var(--accent);
  color: var(--on-accent);
  font: 600 10px/1 var(--ff-sans);
  font-variant-numeric: tabular-nums;
  box-shadow:
    0 0 0 1.5px var(--ring),
    0 1px 2px rgb(0 0 0 / 0.3);
  transition:
    transform 120ms ease,
    opacity 120ms ease;
}
.plan-marker--home {
  background: var(--surface);
  color: var(--accent);
  --ring: var(--accent);
}
/* Fence vertices and drawing pins: plain dots. */
.plan-marker--keep-in,
.plan-marker--keep-out,
.plan-marker--draft {
  min-width: 10px;
  width: 10px;
  height: 10px;
  padding: 0;
}
.plan-marker--keep-in {
  background: var(--ok);
}
.plan-marker--keep-out {
  background: var(--bad);
}
.plan-marker--draft {
  width: 12px;
  height: 12px;
  background: var(--warn);
}
/* "+" handle halfway along an edge: a hollow dot. */
.plan-marker--mid {
  width: 8px;
  min-width: 8px;
  height: 8px;
  background: var(--surface);
  opacity: 0.85;
}
.plan-marker--mid.plan-marker--keep-in {
  --ring: var(--ok);
}
.plan-marker--mid.plan-marker--keep-out {
  --ring: var(--bad);
}
.plan-hit:hover .plan-marker--mid {
  opacity: 1;
  transform: scale(1.4);
}
.plan-marker--fence-return,
.plan-marker--rally {
  min-width: 16px;
  height: 16px;
  padding: 0;
  border-radius: 4px;
  background: var(--warn);
  color: var(--fg);
  font-size: 9px;
}
.plan-marker--dim {
  opacity: 0.35;
}
.plan-marker--selected {
  transform: scale(1.2);
  box-shadow:
    0 0 0 1.5px var(--ring),
    0 0 0 3.5px var(--accent),
    0 1px 2px rgb(0 0 0 / 0.3);
}
.plan-marker--current {
  background: var(--ok);
  box-shadow:
    0 0 0 1.5px var(--ring),
    0 0 0 3.5px color-mix(in srgb, var(--ok) 45%, transparent),
    0 1px 2px rgb(0 0 0 / 0.3);
}
</style>
