<script setup lang="ts">
/** One live number of a sensor page: label, value, and a quiet line under it. */
withDefaults(defineProps<{ label: string; value: string; tone?: 'ok' | 'warn' | 'bad'; note?: string }>(), {
  tone: undefined,
  note: undefined,
})
const toneText = { ok: 'text-ok', warn: 'text-warn', bad: 'text-bad' } as const
</script>

<template>
  <div class="flex min-h-20 min-w-0 flex-col justify-between gap-1 rounded-md bg-surface p-3 shadow-sm">
    <span class="truncate text-caption text-fg-muted">{{ label }}</span>
    <span class="truncate text-title-sm font-semibold tabular-nums" :class="tone && toneText[tone]">{{
      value
    }}</span>
    <span v-if="note !== undefined" class="min-h-4 truncate text-caption text-fg-subtle">{{ note }}</span>
  </div>
</template>
