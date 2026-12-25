<script setup lang="ts">
/**
 * Icon-only button. `label` is required: it becomes the accessible name.
 * `shape="round"` is for pill containers (the dock), so the hover and focus
 * outline follow the container's curve instead of showing square corners.
 */
withDefaults(
  defineProps<{
    label: string
    variant?: 'ghost' | 'secondary'
    pressed?: boolean
    shortcut?: string
    shape?: 'square' | 'round'
  }>(),
  { variant: 'ghost', pressed: undefined, shortcut: undefined, shape: 'square' },
)
</script>

<template>
  <button
    type="button"
    :aria-label="label"
    :title="shortcut ? `${label} (${shortcut})` : label"
    :aria-pressed="pressed"
    :aria-keyshortcuts="shortcut"
    class="inline-flex size-hit shrink-0 items-center justify-center text-fg transition-colors duration-[var(--dur-fast)]"
    :class="[
      shape === 'round' ? 'rounded-pill' : 'rounded-sm',
      variant === 'secondary' ? 'bg-surface-2 hover:bg-surface-3' : 'hover:bg-surface-2',
      pressed ? 'bg-accent-soft text-accent' : '',
    ]"
  >
    <slot />
  </button>
</template>
