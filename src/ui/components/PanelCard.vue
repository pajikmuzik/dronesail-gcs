<script setup lang="ts">
/** A titled section inside a side panel. */
defineProps<{ title?: string }>()
</script>

<template>
  <section class="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3 shadow-sm">
    <h2 v-if="title" class="m-0 px-1 text-label font-semibold text-fg-muted">{{ title }}</h2>
    <slot />
  </section>
</template>
