<script setup lang="ts">
/** A thin progress bar; `percent` is `null` while the total is not known. */
defineProps<{ percent: number | null; label: string }>()
</script>

<template>
  <div
    class="h-1.5 overflow-hidden rounded-pill bg-surface-3"
    role="progressbar"
    :aria-label="label"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="percent === null ? undefined : Math.round(percent)"
  >
    <div
      class="h-full rounded-pill bg-accent"
      :class="{ 'w-full animate-pulse opacity-50 motion-reduce:animate-none': percent === null }"
      :style="percent === null ? undefined : { width: `${percent}%` }"
    />
  </div>
</template>
