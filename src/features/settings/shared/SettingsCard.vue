<script setup lang="ts">
/**
 * A titled group of settings on a Settings tab (ADR 0008): title, optional
 * one-line explanation, optional actions on the right, then the content.
 */
defineProps<{ title?: string; description?: string }>()
</script>

<template>
  <section class="flex min-w-0 flex-col gap-4 rounded-md bg-surface p-5 shadow-sm">
    <header v-if="title || $slots.actions" class="flex min-h-9 items-start justify-between gap-4">
      <div class="flex min-w-0 flex-col gap-0.5">
        <h2 v-if="title" class="m-0 text-title-sm font-semibold">{{ title }}</h2>
        <p v-if="description" class="m-0 text-body-sm text-fg-muted">{{ description }}</p>
      </div>
      <div v-if="$slots.actions" class="flex shrink-0 items-center gap-2"><slot name="actions" /></div>
    </header>
    <slot />
  </section>
</template>
