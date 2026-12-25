<script setup lang="ts">
/**
 * Label + control + hint/error, shared by all form fields. `hideLabel` keeps
 * the label for screen readers only, for compact rows where the control's
 * own text says what it is; `'short'` does that only on short screens.
 */
export type HideLabel = boolean | 'short'
defineProps<{ id: string; label: string; hint?: string; error?: string; hideLabel?: HideLabel }>()
</script>

<template>
  <div class="flex flex-col gap-1.5">
    <label
      :for="id"
      class="text-label font-medium text-fg-muted"
      :class="{ 'sr-only': hideLabel === true, '[@media(max-height:820px)]:sr-only': hideLabel === 'short' }"
      >{{ label }}</label
    >
    <slot />
    <p v-if="error" :id="`${id}-error`" class="m-0 text-caption text-bad" role="alert">{{ error }}</p>
    <p v-else-if="hint" :id="`${id}-hint`" class="m-0 text-caption text-fg-muted">{{ hint }}</p>
  </div>
</template>
