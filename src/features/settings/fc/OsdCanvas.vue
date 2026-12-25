<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { OSD_SYMBOL_PATHS } from './osdSymbols'
import {
  clampPlace,
  visibleCells,
  type OsdCell,
  type OsdElement,
  type OsdGrid,
  type OsdProblem,
  type Place,
} from './osdLayout'

/**
 * One OSD screen as the pilot's goggles divide it: a grid of character cells
 * over sky and ground. Items are dragged cell by cell, or moved with the
 * arrow keys. It only reports moves; the page writes them.
 */
const props = defineProps<{
  elements: readonly OsdElement[]
  grid: OsdGrid
  /** Width / height of the box, the same for every grid on offer, so switching moves nothing. */
  ratio: number
  selected: string | null
  problems: ReadonlyMap<string, OsdProblem>
  disabled: boolean
  label: string
  describedby?: string
}>()
const emit = defineEmits<{
  select: [id: string]
  /** While dragging: show it there. */
  move: [id: string, to: Place]
  /** Let go. */
  drop: [id: string, to: Place]
  /** The drag was broken off. */
  cancel: []
  /** One cell with the keyboard. */
  step: [id: string, to: Place]
}>()
const { t } = useI18n()

/** A character of the OSD chip is 12 × 18 pixels. */
const CELL_W = 12
const CELL_H = 18
/** How far beside an item a finger still takes hold of it, on the screen. */
const REACH_PX = 22

const svg = ref<SVGSVGElement | null>(null)
const width = computed(() => props.grid.cols * CELL_W)
const height = computed(() => props.grid.rows * CELL_H)

/** Items that are on, and the selected one even if it is off, so it can be placed first. */
const shown = computed(() => props.elements.filter((e) => e.on || e.id === props.selected))
const drawn = computed(() =>
  shown.value.map((e) => {
    const cells = visibleCells(e, e, props.grid)
    return { e, cells, box: boxOf(cells) }
  }),
)
const box = (id: string | null) => drawn.value.find((d) => d.e.id === id)?.box ?? null

function boxOf(cells: readonly OsdCell[]) {
  if (cells.length === 0) return null
  const cols = cells.map((c) => c.col)
  const rows = cells.map((c) => c.row)
  const x = Math.min(...cols)
  const y = Math.min(...rows)
  return {
    x: x * CELL_W,
    y: y * CELL_H,
    w: (Math.max(...cols) - x + 1) * CELL_W,
    h: (Math.max(...rows) - y + 1) * CELL_H,
  }
}

// ---- dragging ------------------------------------------------------------------------

/** Where the pointer is, in the drawing's own units, and how many of them one screen pixel is. */
function locate(event: PointerEvent) {
  const r = svg.value!.getBoundingClientRect()
  const scale = Math.min(r.width / width.value, r.height / height.value) || 1
  return {
    x: (event.clientX - r.left - (r.width - width.value * scale) / 2) / scale,
    y: (event.clientY - r.top - (r.height - height.value * scale) / 2) / scale,
    unit: 1 / scale,
  }
}

/** The item under the pointer, else the nearest within reach; large ones only if nothing else is there. */
function itemAt(at: { x: number; y: number; unit: number }): OsdElement | null {
  let best: { e: OsdElement; distance: number } | null = null
  for (const { e, cells } of drawn.value) {
    for (const c of cells) {
      const dx = Math.max(c.col * CELL_W - at.x, 0, at.x - (c.col + 1) * CELL_W)
      const dy = Math.max(c.row * CELL_H - at.y, 0, at.y - (c.row + 1) * CELL_H)
      const away = Math.hypot(dx, dy)
      if (away > REACH_PX * at.unit) continue
      const distance = away + (e.backdrop ? REACH_PX * at.unit : 0)
      // The one drawn later lies on top.
      if (!best || distance <= best.distance) best = { e, distance }
    }
  }
  return best?.e ?? null
}

const drag = ref<{
  id: string
  pointer: number
  from: Place
  grabX: number
  grabY: number
  to: Place
} | null>(null)

function onDown(event: PointerEvent) {
  if (event.button !== 0 || drag.value) return
  const at = locate(event)
  const e = itemAt(at)
  if (!e) return
  emit('select', e.id)
  if (props.disabled) return
  svg.value?.setPointerCapture?.(event.pointerId)
  const from = { x: e.x, y: e.y }
  drag.value = {
    id: e.id,
    pointer: event.pointerId,
    from,
    grabX: at.x / CELL_W - e.x,
    grabY: at.y / CELL_H - e.y,
    to: from,
  }
}
function onMove(event: PointerEvent) {
  const d = drag.value
  const e = d && props.elements.find((one) => one.id === d.id)
  if (!d || !e || event.pointerId !== d.pointer) return
  const at = locate(event)
  const wanted = { x: Math.round(at.x / CELL_W - d.grabX), y: Math.round(at.y / CELL_H - d.grabY) }
  const to = clampPlace(e, wanted, props.grid, d.from)
  if (to.x === d.to.x && to.y === d.to.y) return
  d.to = to
  emit('move', d.id, to)
}
function onUp(event: PointerEvent) {
  const d = drag.value
  if (!d || event.pointerId !== d.pointer) return
  drag.value = null
  if (props.disabled || (d.to.x === d.from.x && d.to.y === d.from.y)) emit('cancel')
  else emit('drop', d.id, d.to)
}
function cancel() {
  if (!drag.value) return
  drag.value = null
  emit('cancel')
}

// ---- keyboard ------------------------------------------------------------------------

const ARROWS: Record<string, readonly [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
}
function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && drag.value) {
    // Only the drag ends, not the settings page.
    event.preventDefault()
    event.stopPropagation()
    cancel()
    return
  }
  const by = ARROWS[event.key]
  const e = props.elements.find((one) => one.id === props.selected)
  if (!by || !e || drag.value) return
  event.preventDefault()
  if (props.disabled) return
  const to = clampPlace(e, { x: e.x + by[0], y: e.y + by[1] }, props.grid, e)
  if (to.x !== e.x || to.y !== e.y) emit('step', e.id, to)
}

/** Several letters (a unit) are squeezed into their one cell, as in the OSD's own fonts. */
const isPacked = (text: string) => /^\d\.$/.test(text)
const isNarrow = (text: string) => text.length > 1 && !isPacked(text)
</script>

<template>
  <div class="w-full overflow-hidden rounded-md bg-black" :style="{ aspectRatio: ratio }">
    <svg
      ref="svg"
      :viewBox="`0 0 ${width} ${height}`"
      class="block size-full rounded-md -outline-offset-6 select-none focus-visible:outline-3 focus-visible:outline-(--hud-fg)"
      :class="disabled ? 'opacity-70' : ''"
      tabindex="0"
      role="application"
      :aria-label="label"
      :aria-roledescription="t('fc.osd.canvas.role')"
      :aria-describedby="describedby"
      aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown"
      data-testid="osd-canvas"
      @pointerdown="onDown"
      @pointermove="onMove"
      @pointerup="onUp"
      @pointercancel="cancel"
      @keydown="onKeydown"
    >
      <defs>
        <pattern id="osd-grid" :width="CELL_W" :height="CELL_H" patternUnits="userSpaceOnUse">
          <path
            :d="`M ${CELL_W} 0 H 0 V ${CELL_H}`"
            fill="none"
            stroke="var(--hud-fg)"
            stroke-opacity="0.13"
            stroke-width="0.5"
          />
        </pattern>
      </defs>
      <rect :width="width" :height="height" fill="var(--hud-sky)" />
      <rect :y="height / 2" :width="width" :height="height / 2" fill="var(--hud-ground)" />
      <rect :width="width" :height="height" fill="url(#osd-grid)" />

      <g
        v-for="d in drawn"
        :key="d.e.id"
        :opacity="d.e.on ? 1 : 0.5"
        :data-testid="`osd-item-${d.e.id}`"
        :data-x="d.e.x"
        :data-y="d.e.y"
      >
        <!-- Holding an item drags it; a finger anywhere else scrolls the page. -->
        <rect
          v-if="d.box"
          :x="d.box.x - 6"
          :y="d.box.y - 6"
          :width="d.box.w + 12"
          :height="d.box.h + 12"
          fill="transparent"
          class="touch-none"
          :class="disabled ? '' : drag ? 'cursor-grabbing' : 'cursor-grab'"
        />
        <g class="pointer-events-none" aria-hidden="true">
          <template v-for="(c, i) in d.cells" :key="i">
            <path
              v-if="c.symbol"
              :d="OSD_SYMBOL_PATHS[c.symbol]"
              :transform="`translate(${c.col * CELL_W} ${c.row * CELL_H})`"
              class="osd-symbol"
            />
            <template v-else-if="c.text !== ' '">
              <text
                :x="(c.col + 0.5) * CELL_W"
                :y="(c.row + 0.5) * CELL_H"
                :font-size="isNarrow(c.text!) ? 7.5 : 15"
                :textLength="isNarrow(c.text!) ? CELL_W - 1 : undefined"
                lengthAdjust="spacingAndGlyphs"
                class="osd-text"
              >
                {{ isPacked(c.text!) ? c.text![0] : c.text }}
              </text>
              <!-- A packed decimal point sits in the digit's own cell. -->
              <circle
                v-if="isPacked(c.text!)"
                :cx="(c.col + 1) * CELL_W - 0.4"
                :cy="(c.row + 0.5) * CELL_H + 5"
                r="1.2"
                class="osd-point"
              />
            </template>
          </template>
        </g>
        <rect
          v-if="d.box && problems.has(d.e.id)"
          :x="d.box.x"
          :y="d.box.y"
          :width="d.box.w"
          :height="d.box.h"
          class="pointer-events-none"
          fill="none"
          stroke="var(--hud-symbol)"
          stroke-width="1"
          stroke-dasharray="3 2"
        />
      </g>
      <rect
        v-if="box(selected)"
        :x="box(selected)!.x - 1.5"
        :y="box(selected)!.y - 1.5"
        :width="box(selected)!.w + 3"
        :height="box(selected)!.h + 3"
        rx="2"
        class="pointer-events-none"
        fill="var(--hud-fg)"
        fill-opacity="0.16"
        stroke="var(--hud-fg)"
        stroke-width="1.5"
        data-testid="osd-selected"
      />
    </svg>
  </div>
</template>

<style scoped>
/* White on a black edge, readable on any picture, as the OSD chip draws it. */
.osd-text {
  font-family: var(--ff-mono);
  font-weight: 700;
  text-anchor: middle;
  dominant-baseline: central;
  fill: var(--hud-fg);
  stroke: #000;
  stroke-width: 2;
  stroke-linejoin: round;
  paint-order: stroke;
}
.osd-point {
  fill: var(--hud-fg);
  stroke: #000;
  stroke-width: 0.8;
  paint-order: stroke;
}
.osd-symbol {
  fill: none;
  stroke: var(--hud-fg);
  stroke-width: 1.3;
  stroke-linecap: round;
  stroke-linejoin: round;
  filter: drop-shadow(0 0 0.6px #000) drop-shadow(0 0 0.6px #000);
}
</style>
