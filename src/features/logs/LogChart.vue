<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import uPlot from 'uplot'
import 'uplot/dist/uPlot.min.css'
import { X } from '@lucide/vue'
import { tokenColor } from '@/app/mapStyle'
import type { LogSeries, LogSpan } from '@/services/logsApi'
import type { PlottedField } from '@/stores/logView'
import { alignSeries, hasLineIn, timeTicks } from './logData'
import { axisText, logTime, unitText, valueText } from './logText'

/**
 * One plot: fields of one unit over time. A tap goes to that time, a
 * sideways drag zooms in; a vertical swipe still scrolls the page. Colours
 * and fonts are read when the chart is made, so the parent re-creates it
 * (by key) for another theme.
 */
const props = defineProps<{
  fields: readonly PlottedField[]
  /** Samples of `fields`, in the same order; missing while loading. */
  series: readonly (LogSeries | undefined)[]
  /** The part of the log the samples are of. */
  span: LogSpan
  /** Values at the replay time or under the pointer. */
  values: readonly (number | null)[]
  view: LogSpan
  time: number
  /** Time under the pointer in any of the plots. */
  hover: number | null
}>()
const emit = defineEmits<{
  seek: [time: number]
  zoom: [start: number, end: number]
  hover: [time: number | null]
  remove: [field: PlottedField]
}>()
const { t } = useI18n()

/** Fixed, so that all plots share one time axis and nothing moves with the values. */
const AXIS_WIDTH = 60
const AXIS_HEIGHT = 26
const PADDING_RIGHT = 12
const PADDING_TOP = 8
/** Room for one time label. */
const TICK_SPACING = 70
/** A pointer that moved less than this was a tap. */
const DRAG_PX = 6

const host = ref<HTMLDivElement | null>(null)
const width = ref(0)
let plot: uPlot | null = null
let observer: ResizeObserver | null = null

const plotWidth = computed(() => Math.max(1, width.value - AXIS_WIDTH - PADDING_RIGHT))
const viewWidth = computed(() => Math.max(1e-9, props.view.end_s - props.view.start_s))

const loaded = computed(() => props.series.every((s) => s !== undefined))
/** Judged for the part the samples are of: they say nothing about the next one. */
const hasValues = computed(() => props.series.some((s) => s !== undefined && hasLineIn(s, props.span)))

function data(): uPlot.AlignedData {
  const known = props.series.filter((s) => s !== undefined)
  return known.length === props.fields.length ? alignSeries(known) : [[], ...props.fields.map(() => [])]
}

function options(el: HTMLElement): uPlot.Options {
  const font = `11px ${getComputedStyle(el).fontFamily}`
  const line = tokenColor('--line', '#d9dde1')
  const ink = tokenColor('--fg-muted', '#5b6570')
  return {
    width: Math.max(1, el.clientWidth),
    height: Math.max(1, el.clientHeight),
    padding: [PADDING_TOP, PADDING_RIGHT, 0, 0],
    legend: { show: false },
    // The pointer is handled below: uPlot's own handling is for a mouse only.
    cursor: { show: false },
    scales: { x: { time: false, range: () => [props.view.start_s, props.view.end_s] } },
    axes: [
      {
        size: AXIS_HEIGHT,
        font,
        stroke: ink,
        grid: { stroke: line, width: 1 },
        ticks: { show: false },
        splits: () => timeTicks(props.view, plotWidth.value / TICK_SPACING).times,
        values: (_, times) => {
          const { digits } = timeTicks(props.view, plotWidth.value / TICK_SPACING)
          return times.map((x) => logTime(x, digits))
        },
      },
      {
        size: AXIS_WIDTH,
        font,
        stroke: ink,
        grid: { stroke: line, width: 1 },
        ticks: { show: false },
        space: 28,
        values: (_, values, _axis, _space, step) => values.map((v) => axisText(v, step)),
      },
    ],
    series: [
      {},
      ...props.fields.map((f) => ({
        stroke: tokenColor(`--chart-${f.slot + 1}`, '#257de0'),
        width: 1.5,
        points: { size: 4 },
      })),
    ],
  }
}

onMounted(() => {
  const el = host.value
  if (!el) return
  width.value = el.clientWidth
  plot = new uPlot(options(el), data(), el)
  observer = new ResizeObserver(() => {
    width.value = el.clientWidth
    plot?.setSize({ width: Math.max(1, el.clientWidth), height: Math.max(1, el.clientHeight) })
  })
  observer.observe(el)
})
onBeforeUnmount(() => {
  observer?.disconnect()
  plot?.destroy()
  plot = null
})

watch(
  () => props.series,
  () => plot?.setData(data()),
)
// The old samples stay in place until those of the new part arrive.
watch(
  () => props.view,
  (view) => plot?.setScale('x', { min: view.start_s, max: view.end_s }),
)

// ---- lines over the plot ------------------------------------------------------

function lineStyle(time: number | null) {
  if (time === null || time < props.view.start_s || time > props.view.end_s) return null
  const x = AXIS_WIDTH + ((time - props.view.start_s) / viewWidth.value) * plotWidth.value
  return { transform: `translateX(${x}px)` }
}
const timeLine = computed(() => lineStyle(props.time))
const hoverLine = computed(() => lineStyle(props.hover))

// ---- pointer ------------------------------------------------------------------

const drag = ref<{ from: number; to: number } | null>(null)
let pressed: { id: number; x: number } | null = null

/** Position in the plot, 0…plotWidth. */
function plotX(event: PointerEvent): number {
  const left = host.value?.getBoundingClientRect().left ?? 0
  return Math.min(Math.max(0, event.clientX - left - AXIS_WIDTH), plotWidth.value)
}
const timeAtX = (x: number) => props.view.start_s + (x / plotWidth.value) * viewWidth.value

function onDown(event: PointerEvent) {
  if (event.button !== 0 || pressed) return
  pressed = { id: event.pointerId, x: plotX(event) }
  host.value?.setPointerCapture?.(event.pointerId)
}
function onMove(event: PointerEvent) {
  const x = plotX(event)
  if (event.pointerType === 'mouse') emit('hover', timeAtX(x))
  if (pressed?.id !== event.pointerId) return
  if (drag.value || Math.abs(x - pressed.x) > DRAG_PX) drag.value = { from: pressed.x, to: x }
}
function onUp(event: PointerEvent) {
  if (pressed?.id !== event.pointerId) return
  const { x } = pressed
  const zoomed = drag.value
  release()
  if (zoomed)
    emit('zoom', timeAtX(Math.min(zoomed.from, zoomed.to)), timeAtX(Math.max(zoomed.from, zoomed.to)))
  else emit('seek', timeAtX(x))
}
function release() {
  pressed = null
  drag.value = null
}
const dragStyle = computed(() => {
  if (!drag.value) return null
  const { from, to } = drag.value
  return { left: `${AXIS_WIDTH + Math.min(from, to)}px`, width: `${Math.abs(to - from)}px` }
})
</script>

<template>
  <section class="flex flex-1 flex-col" :data-testid="`log-plot-${fields[0]?.plot}`">
    <ul class="m-0 flex list-none flex-wrap items-center p-0 pl-2">
      <li v-for="(field, index) in fields" :key="field.key" class="flex items-center text-body-sm">
        <span
          class="mr-1.5 size-2.5 shrink-0 rounded-full"
          :style="{ background: `var(--chart-${field.slot + 1})` }"
          aria-hidden="true"
        />
        <span class="font-medium">{{ field.key }}</span>
        <!-- A fixed width: the names must not move while the values change. -->
        <span class="tabular ml-1.5 inline-block min-w-18 text-fg-muted">
          {{ valueText(values[index]) }} {{ unitText(field.unit) }}
        </span>
        <button
          type="button"
          class="-ml-2 inline-flex size-hit items-center justify-center rounded-sm text-fg-subtle hover:bg-surface-2 hover:text-fg"
          :aria-label="t('logs.view.remove', { field: field.key })"
          @click="emit('remove', field)"
        >
          <X class="size-4" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <!-- A minimum here, not for the section: a second row of names must not flatten the plot. -->
    <div class="relative min-h-36 flex-1">
      <div
        ref="host"
        class="absolute inset-0 cursor-crosshair touch-pan-y overflow-hidden select-none"
        role="img"
        :aria-label="t('logs.view.plotOf', { fields: fields.map((f) => f.key).join(', ') })"
        data-testid="log-plot-area"
        @pointerdown="onDown"
        @pointermove="onMove"
        @pointerup="onUp"
        @pointercancel="release"
        @pointerleave="emit('hover', null)"
      />
      <div
        class="pointer-events-none absolute inset-x-0 overflow-hidden"
        :style="{ top: `${PADDING_TOP}px`, bottom: `${AXIS_HEIGHT}px` }"
      >
        <div v-if="hoverLine" class="absolute inset-y-0 left-0 w-px bg-fg-subtle" :style="hoverLine" />
        <div
          v-if="timeLine"
          class="absolute inset-y-0 left-0 w-0.5 -ml-px bg-fg"
          :style="timeLine"
          data-testid="log-time-line"
        />
        <div v-if="dragStyle" class="absolute inset-y-0 bg-accent-soft opacity-70" :style="dragStyle" />
      </div>
      <p
        v-if="!loaded || !hasValues"
        class="pointer-events-none absolute inset-0 m-0 flex items-center justify-center pb-6 pl-14 text-body-sm text-fg-muted"
      >
        {{ loaded ? t('logs.view.noValues') : t('logs.view.waiting') }}
      </p>
    </div>
  </section>
</template>
