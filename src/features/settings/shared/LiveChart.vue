<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

/**
 * A rolling line chart of live values (newest on the right). Every series
 * is named in the legend together with its latest value in text, so colour
 * never carries meaning alone (two of the three chart colours are below 3:1
 * on the light surface). The scale steps to round numbers (1, 2, 2.5, 5),
 * so its labels change only when the data crosses a step; a stale chart is
 * dimmed.
 * No hover layer: the values that matter are always shown in the legend.
 */
export interface ChartSeries {
  key: string
  label: string
  color: 'chart-1' | 'chart-2' | 'chart-3'
  values: readonly (number | null)[]
}

const props = withDefaults(
  defineProps<{
    series: readonly ChartSeries[]
    /** Samples across the plot. */
    capacity: number
    unit: string
    digits?: number
    /** `symmetric`: −max…max around zero (sensor axes); `zero`: 0…max (counts). */
    range?: 'symmetric' | 'zero'
    /** The scale never gets smaller than this. */
    minExtent?: number
    stale?: boolean
    label: string
  }>(),
  { digits: 2, range: 'symmetric', minExtent: 1, stale: false },
)
const { t } = useI18n()

const W = 600
const H = 160
const STROKE: Record<ChartSeries['color'], string> = {
  'chart-1': 'stroke-chart-1',
  'chart-2': 'stroke-chart-2',
  'chart-3': 'stroke-chart-3',
}
const FILL: Record<ChartSeries['color'], string> = {
  'chart-1': 'bg-chart-1',
  'chart-2': 'bg-chart-2',
  'chart-3': 'bg-chart-3',
}

/** The next 1, 2, 2.5 or 5 × 10ⁿ at or above `x`. */
function niceCeil(x: number): number {
  const e = 10 ** Math.floor(Math.log10(x))
  return ([1, 2, 2.5, 5, 10].find((m) => m * e >= x - 1e-9) ?? 10) * e
}

const extent = computed(() => {
  let peak = props.minExtent
  for (const s of props.series)
    for (const v of s.values) if (v !== null && Number.isFinite(v)) peak = Math.max(peak, Math.abs(v))
  return niceCeil(peak)
})
const lo = computed(() => (props.range === 'symmetric' ? -extent.value : 0))
const hi = computed(() => extent.value)

const fmtScale = (v: number) => (Number.isInteger(v) ? String(v) : v.toFixed(1))
const ticks = computed(() =>
  props.range === 'symmetric'
    ? [hi.value, 0, lo.value].map(fmtScale)
    : [hi.value, hi.value / 2, 0].map(fmtScale),
)

const y = (v: number) => H - ((v - lo.value) / (hi.value - lo.value)) * H
const x = (i: number) => (props.capacity <= 1 ? W : (i / (props.capacity - 1)) * W)

/** SVG path per series; a gap (`null`) starts a new segment. Right-aligned. */
function path(values: readonly (number | null)[]): string {
  const offset = props.capacity - values.length
  let d = ''
  let pen = false
  values.forEach((v, i) => {
    if (v === null || !Number.isFinite(v)) {
      pen = false
      return
    }
    d += `${pen ? 'L' : 'M'}${x(offset + i).toFixed(1)} ${y(v).toFixed(1)}`
    pen = true
  })
  return d
}

const latest = (s: ChartSeries) => {
  const v = s.values.at(-1)
  return v === null || v === undefined || !Number.isFinite(v) ? '—' : v.toFixed(props.digits)
}
const empty = computed(() => props.series.every((s) => s.values.every((v) => v === null)))
</script>

<template>
  <figure class="m-0 flex min-w-0 flex-col gap-3" :class="stale && 'opacity-55'" :aria-label="label">
    <figcaption class="flex flex-wrap items-baseline gap-x-5 gap-y-1">
      <span v-for="s in series" :key="s.key" class="inline-flex items-baseline gap-2 text-body-sm">
        <span
          class="size-2.5 translate-y-px self-center rounded-full"
          :class="FILL[s.color]"
          aria-hidden="true"
        />
        <span class="text-fg-muted">{{ s.label }}</span>
        <!-- Fixed width: the legend never moves while values change. -->
        <span class="inline-block min-w-[7ch] text-right font-medium tabular-nums">{{ latest(s) }}</span>
      </span>
      <span class="ml-auto text-caption text-fg-subtle">{{ unit }}</span>
    </figcaption>
    <div class="grid grid-cols-[auto_minmax(0,1fr)] gap-2">
      <div
        class="flex h-40 flex-col justify-between text-caption text-fg-subtle tabular-nums"
        aria-hidden="true"
      >
        <span v-for="(tick, i) in ticks" :key="i" class="min-w-[4ch] text-right leading-none">{{
          tick
        }}</span>
      </div>
      <div class="relative h-40 min-w-0">
        <svg
          class="absolute inset-0 size-full overflow-visible"
          :viewBox="`0 0 ${W} ${H}`"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <line
            v-for="gy in [0, H / 2, H]"
            :key="gy"
            x1="0"
            :x2="W"
            :y1="gy"
            :y2="gy"
            class="stroke-line-strong"
            vector-effect="non-scaling-stroke"
            stroke-width="1"
          />
          <path
            v-for="s in series"
            :key="s.key"
            :d="path(s.values)"
            fill="none"
            :class="STROKE[s.color]"
            stroke-width="2"
            stroke-linejoin="round"
            stroke-linecap="round"
            vector-effect="non-scaling-stroke"
          />
        </svg>
        <p v-if="empty" class="absolute inset-0 m-0 grid place-items-center">
          <span class="bg-surface px-2 text-body-sm text-fg-subtle">{{ t('sensors.chart.waiting') }}</span>
        </p>
      </div>
    </div>
  </figure>
</template>
