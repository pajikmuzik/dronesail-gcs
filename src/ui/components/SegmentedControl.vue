<script setup lang="ts" generic="T extends string">
import type { Component } from 'vue'
import { ToggleGroupItem, ToggleGroupRoot } from 'reka-ui'

/**
 * Pick exactly one of a few options (Plan|Live, theme, link type).
 * Arrow keys move between options; one option is always selected.
 */
const props = withDefaults(
  defineProps<{
    options: readonly { value: T; label: string; icon?: Component; shortcut?: string; disabled?: boolean }[]
    label: string
    size?: 'md' | 'sm'
  }>(),
  { size: 'md' },
)
const model = defineModel<T>({ required: true })

function onUpdate(value: unknown) {
  // Reka emits '' when the active item is clicked again: keep the selection.
  if (typeof value === 'string' && value !== '' && props.options.some((o) => o.value === value)) {
    model.value = value as T
  }
}
</script>

<template>
  <ToggleGroupRoot
    type="single"
    :model-value="model"
    :aria-label="label"
    class="inline-flex rounded-sm bg-surface-2 p-1"
    @update:model-value="onUpdate"
  >
    <ToggleGroupItem
      v-for="option in options"
      :key="option.value"
      :value="option.value"
      :disabled="option.disabled"
      :aria-keyshortcuts="option.shortcut"
      :title="option.shortcut ? `${option.label} (${option.shortcut})` : undefined"
      class="inline-flex items-center justify-center gap-1.5 rounded-[calc(var(--r-sm)-2px)] font-medium text-fg-muted transition-colors duration-[var(--dur-fast)] hover:text-fg data-[disabled]:cursor-not-allowed data-[disabled]:text-fg-subtle data-[disabled]:hover:text-fg-subtle data-[state=on]:bg-surface data-[state=on]:text-fg data-[state=on]:shadow-sm"
      :class="size === 'sm' ? 'min-h-9 px-3 text-label' : 'min-h-[calc(var(--hit)-0.5rem)] px-4 text-body-sm'"
    >
      <component :is="option.icon" v-if="option.icon" class="size-4" aria-hidden="true" />
      {{ option.label }}
    </ToggleGroupItem>
  </ToggleGroupRoot>
</template>
