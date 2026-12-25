<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useUnits } from '@/composables/useUnits'

/**
 * Where the receiver thinks it is, fix by fix, around the average of the
 * shown fixes: a still vehicle's spread is the GPS noise. North is up, the
 * scale is the same on both axes and steps to round distances; the newest
 * fix is drawn on top in the accent colour.
 */
export interface Fix {
  lat: number
  lon: number
}

const props = defineProps<{ fixes: readonly (Fix | null)[]; stale?: boolean }>()
const { t } = useI18n()
const units = useUnits()

const M_PER_DEG = 111_320
const SIZE = 100

/** The next 1, 2, 2.5 or 5 × 10ⁿ at or above `x`. */
function niceCeil(x: number): number {
  const e = 10 ** Math.floor(Math.log10(x))
  return ([1, 2, 2.5, 5, 10].find((m) => m * e >= x - 1e-9) ?? 10) * e
}

const points = computed(() => props.fixes.filter((f): f is Fix => f !== null))
const offsets = computed(() => {
  const list = points.value
  if (list.length === 0) return []
  const lat0 = list.reduce((s, p) => s + p.lat, 0) / list.length
  const lon0 = list.reduce((s, p) => s + p.lon, 0) / list.length
  const k = Math.cos((lat0 * Math.PI) / 180)
  return list.map((p) => ({ north: (p.lat - lat0) * M_PER_DEG, east: (p.lon - lon0) * M_PER_DEG * k }))
})
/** Outer ring radius in metres; at least 1 m so noise-free SITL still has a scale. */
const radius = computed(() => niceCeil(Math.max(1, ...offsets.value.map((o) => Math.hypot(o.north, o.east)))))
const scale = computed(() => SIZE / 2 / radius.value)
const dots = computed(() =>
  offsets.value.map((o) => ({ cx: SIZE / 2 + o.east * scale.value, cy: SIZE / 2 - o.north * scale.value })),
)
const ring = computed(() => units.altitude(radius.value, radius.value < 10 ? 1 : 0))
</script>

<template>
  <figure class="m-0 flex flex-col items-center gap-2" :class="stale && 'opacity-55'">
    <svg
      class="aspect-square w-full max-w-64"
      :viewBox="`-4 -4 ${SIZE + 8} ${SIZE + 8}`"
      role="img"
      :aria-label="t('sensors.gps.scatterLabel', { n: points.length, r: `${ring.text} ${ring.unit}` })"
    >
      <circle
        :cx="SIZE / 2"
        :cy="SIZE / 2"
        :r="SIZE / 2"
        class="fill-none stroke-line-strong"
        stroke-width="0.5"
      />
      <circle :cx="SIZE / 2" :cy="SIZE / 2" :r="SIZE / 4" class="fill-none stroke-line" stroke-width="0.5" />
      <line :x1="SIZE / 2" y1="0" :x2="SIZE / 2" :y2="SIZE" class="stroke-line" stroke-width="0.5" />
      <line x1="0" :y1="SIZE / 2" :x2="SIZE" :y2="SIZE / 2" class="stroke-line" stroke-width="0.5" />
      <text :x="SIZE / 2 + 1.5" y="5" class="fill-fg-subtle text-[5px]">{{ t('sensors.gps.north') }}</text>
      <circle
        v-for="(d, i) in dots.slice(0, -1)"
        :key="i"
        :cx="d.cx"
        :cy="d.cy"
        r="1.6"
        class="fill-chart-1 opacity-45"
      />
      <circle
        v-if="dots.length > 0"
        :cx="dots.at(-1)!.cx"
        :cy="dots.at(-1)!.cy"
        r="2.6"
        class="fill-accent stroke-surface"
        stroke-width="0.8"
      />
    </svg>
    <figcaption class="text-caption text-fg-muted tabular-nums">
      {{
        points.length === 0
          ? t('sensors.gps.noFixes')
          : t('sensors.gps.scatterCaption', { n: points.length, r: `${ring.text} ${ring.unit}` })
      }}
    </figcaption>
  </figure>
</template>
