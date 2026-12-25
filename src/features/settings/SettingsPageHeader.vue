<script setup lang="ts">
import { inject } from 'vue'
import { SETTINGS_IN_TAB } from './settingsContext'

/**
 * Header every Settings page starts with: title, one-line explanation,
 * optional details, actions. Inside a tab (ADR 0008) the page title is the
 * category's, so this header steps down to a section heading.
 */
defineProps<{ title: string; description: string }>()
const inTab = inject(SETTINGS_IN_TAB, false)
</script>

<template>
  <header v-if="inTab" class="flex items-start justify-between gap-6">
    <div class="flex max-w-2xl min-w-0 flex-col gap-1">
      <h2 class="m-0 text-title-sm font-semibold">{{ title }}</h2>
      <p class="m-0 text-body-sm text-fg-muted">{{ description }}</p>
      <slot />
    </div>
    <div v-if="$slots.actions" class="flex shrink-0 gap-2"><slot name="actions" /></div>
  </header>
  <header v-else class="flex items-start justify-between gap-6 border-b border-line pb-5">
    <div class="flex max-w-2xl min-w-0 flex-col gap-1">
      <h1 class="m-0 text-title font-semibold tracking-tight">{{ title }}</h1>
      <p class="m-0 text-body text-fg-muted">{{ description }}</p>
      <slot />
    </div>
    <div v-if="$slots.actions" class="flex shrink-0 gap-2"><slot name="actions" /></div>
  </header>
</template>
