<script setup lang="ts">
/** Large state indicator, e.g. ARMED / DISARMED / NO VEHICLE. */
withDefaults(
  defineProps<{
    label: string
    tone?: 'neutral' | 'ok' | 'warn' | 'bad' | 'accent'
    size?: 'md' | 'lg'
  }>(),
  { tone: 'neutral', size: 'md' },
)

const toneClass = {
  neutral: 'bg-surface-2 text-fg-muted',
  ok: 'bg-ok-soft text-ok',
  warn: 'bg-warn-soft text-warn',
  bad: 'bg-bad-soft text-bad',
  accent: 'bg-accent-soft text-accent',
} as const
const dotClass = {
  neutral: 'bg-fg-subtle',
  ok: 'bg-ok',
  warn: 'bg-warn',
  bad: 'bg-bad',
  accent: 'bg-accent',
} as const
</script>

<template>
  <div
    role="status"
    class="inline-flex items-center justify-center gap-2 rounded-pill font-semibold tracking-wide uppercase"
    :class="[toneClass[tone], size === 'lg' ? 'min-h-11 px-5 text-body' : 'min-h-8 px-3 text-label']"
  >
    <span class="size-2 shrink-0 rounded-full" :class="dotClass[tone]" aria-hidden="true" />
    <span class="min-w-0 py-1 text-center [overflow-wrap:anywhere]">{{ label }}</span>
  </div>
</template>
