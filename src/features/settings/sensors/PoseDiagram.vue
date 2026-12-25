<script setup lang="ts">
import { computed } from 'vue'
import type { AccelPose } from '@/services/gcsApi'

/**
 * How the vehicle lies in one accelerometer pose: seen from behind for the
 * poses rolled about its length, from its right side for nose down and up.
 * Decoration; the pose is always named beside it.
 */
const props = defineProps<{ pose: AccelPose }>()

const side = computed(() => props.pose === 'nose_down' || props.pose === 'nose_up')
const turn = computed(
  () => ({ level: 0, left_side: -90, right_side: 90, nose_down: 90, nose_up: -90, back: 180 })[props.pose],
)
/** Half the vehicle's size across the ground, so it always stands on the line. */
const rest = computed(() => ({ 0: 8, 180: 12 })[Math.abs(turn.value)] ?? 24)
</script>

<template>
  <svg viewBox="0 0 64 60" class="h-15 w-16" fill="none" aria-hidden="true">
    <line x1="4" y1="57" x2="60" y2="57" class="stroke-line-strong" stroke-width="2" stroke-linecap="round" />
    <g
      :transform="`translate(32 ${56 - rest}) rotate(${turn})`"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <!-- Arms, then propellers on top and legs below. -->
      <path d="M-22 -4H22" class="stroke-current" stroke-width="3" />
      <path d="M-24 -10H-12M12 -10H24M-18 -10V-4M18 -10V-4" class="stroke-current" stroke-width="2" />
      <path d="M-7 3L-9 8M7 3L9 8" class="stroke-current" stroke-width="2" />
      <rect x="-9" y="-8" width="18" height="11" rx="3" class="fill-current" />
      <!-- The nose, from the side only. -->
      <path v-if="side" d="M9 -7L16 -2.5L9 2Z" class="fill-accent stroke-accent" stroke-width="1.5" />
    </g>
  </svg>
</template>
