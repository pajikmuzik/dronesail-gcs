<script setup lang="ts">
/**
 * The bottom line of a calibration card: what happens now, and the buttons
 * for it. Always there and equally tall, so the card keeps its size.
 */
withDefaults(defineProps<{ text: string; tone?: 'muted' | 'accent' | 'ok' | 'warn' | 'bad' }>(), {
  tone: 'muted',
})
const toneText = {
  muted: 'text-fg-muted',
  accent: 'text-fg font-medium',
  ok: 'text-ok font-medium',
  warn: 'text-warn font-medium',
  bad: 'text-bad font-medium',
} as const
</script>

<template>
  <div class="flex min-h-14 items-center justify-between gap-5 border-t border-line pt-4">
    <p
      class="m-0 min-w-0 text-body-sm text-pretty"
      :class="toneText[tone]"
      role="status"
      data-testid="calibration-status"
    >
      {{ text }}
    </p>
    <div class="flex shrink-0 items-center gap-2"><slot /></div>
  </div>
</template>
