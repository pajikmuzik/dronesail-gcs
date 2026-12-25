<script setup lang="ts">
import { computed } from 'vue'
import { frameShape } from './frameGeometry'

/**
 * Outline of a multicopter frame, front at the top (the small triangle).
 * Drawn in `currentColor`, so the card around it sets the colour. A class
 * with no fixed outline (undefined, scripting) draws a dashed ring.
 */
const props = defineProps<{ frameClass: number; frameType: number | null }>()

const shape = computed(() => frameShape(props.frameClass, props.frameType))
/** Rotor radius: as large as fits between neighbouring arms. */
const rotorR = computed(() => {
  const s = shape.value
  if (s?.kind !== 'rotors') return 0
  const n = s.rotors.length
  return n <= 1 ? 0.75 : Math.min(0.45, 0.95 * Math.sin(Math.PI / n))
})
/** Bars of an H (left and right sides) or I (front and back) body, between rotors on the same side. */
const bars = computed(() => {
  const s = shape.value
  if (s?.kind !== 'rotors' || s.body === 'none') return []
  const side = (r: { x: number; y: number }) => (s.body === 'h' ? Math.sign(r.x) : Math.sign(r.y))
  const groups = [-1, 1].map((g) => s.rotors.filter((r) => side(r) === g))
  return groups.flatMap((g) => {
    const sorted = [...g].sort((a, b) => (s.body === 'h' ? a.y - b.y : a.x - b.x))
    const first = sorted[0]
    const last = sorted.at(-1)
    return first && last ? [{ x1: first.x, y1: -first.y, x2: last.x, y2: -last.y }] : []
  })
})
</script>

<template>
  <svg viewBox="-1.6 -1.6 3.2 3.2" class="size-full" fill="none" stroke="currentColor" aria-hidden="true">
    <path d="M -0.16 -1.42 L 0 -1.6 L 0.16 -1.42 Z" fill="currentColor" stroke="none" />
    <template v-if="shape?.kind === 'rotors'">
      <!-- Arms from the centre, or the H / I body with its cross bar. -->
      <template v-if="shape.body === 'none'">
        <line
          v-for="(r, i) in shape.rotors"
          :key="`arm-${i}`"
          x1="0"
          y1="0"
          :x2="r.x"
          :y2="-r.y"
          stroke-width="0.12"
          stroke-linecap="round"
        />
      </template>
      <template v-else>
        <line
          v-for="(b, i) in bars"
          :key="`bar-${i}`"
          v-bind="b"
          stroke-width="0.12"
          stroke-linecap="round"
        />
        <line
          :x1="shape.body === 'h' ? -0.7 : 0"
          :y1="shape.body === 'h' ? 0 : -0.7"
          :x2="shape.body === 'h' ? 0.7 : 0"
          :y2="shape.body === 'h' ? 0 : 0.7"
          stroke-width="0.12"
          stroke-linecap="round"
        />
      </template>
      <circle r="0.2" fill="currentColor" stroke="none" />
      <g v-for="(r, i) in shape.rotors" :key="`rotor-${i}`">
        <circle :cx="r.x" :cy="-r.y" :r="rotorR" stroke-width="0.07" class="fill-surface" />
        <circle v-if="r.coax" :cx="r.x" :cy="-r.y" :r="rotorR * 0.55" stroke-width="0.07" />
      </g>
    </template>
    <template v-else-if="shape?.kind === 'heli'">
      <template v-if="shape.discs === 1">
        <line x1="0" y1="0" x2="0" y2="1.35" stroke-width="0.12" stroke-linecap="round" />
        <circle cx="0" cy="1.3" r="0.22" stroke-width="0.07" />
        <circle cx="0" cy="-0.1" r="1.15" stroke-width="0.07" />
      </template>
      <template v-else>
        <line x1="0" y1="-0.7" x2="0" y2="0.7" stroke-width="0.12" stroke-linecap="round" />
        <circle cx="0" cy="-0.7" r="0.8" stroke-width="0.07" class="fill-surface" />
        <circle cx="0" cy="0.7" r="0.8" stroke-width="0.07" />
      </template>
      <circle r="0.18" fill="currentColor" stroke="none" />
    </template>
    <circle v-else r="1.1" stroke-width="0.07" stroke-dasharray="0.18 0.14" />
  </svg>
</template>
