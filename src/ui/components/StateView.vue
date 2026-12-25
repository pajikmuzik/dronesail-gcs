<script setup lang="ts">
import { LoaderCircle, CircleAlert, Inbox } from '@lucide/vue'

/** Empty, loading and error states with one consistent look. */
withDefaults(
  defineProps<{
    kind?: 'empty' | 'loading' | 'error'
    title: string
    description?: string
    compact?: boolean
  }>(),
  { kind: 'empty', description: undefined, compact: false },
)
</script>

<template>
  <div
    class="flex flex-col items-center justify-center text-center"
    :class="compact ? 'gap-1.5 px-3 py-4' : 'gap-2 px-6 py-10'"
    :role="kind === 'error' ? 'alert' : undefined"
    :aria-busy="kind === 'loading' || undefined"
  >
    <slot name="icon">
      <LoaderCircle v-if="kind === 'loading'" class="size-5 animate-spin text-fg-subtle" aria-hidden="true" />
      <CircleAlert v-else-if="kind === 'error'" class="size-5 text-bad" aria-hidden="true" />
      <Inbox v-else class="size-5 text-fg-subtle" aria-hidden="true" />
    </slot>
    <p class="m-0 font-medium" :class="compact ? 'text-body-sm' : 'text-body'">{{ title }}</p>
    <p v-if="description" class="m-0 max-w-80 text-body-sm text-fg-muted">{{ description }}</p>
    <div v-if="$slots.default" class="mt-2"><slot /></div>
  </div>
</template>
