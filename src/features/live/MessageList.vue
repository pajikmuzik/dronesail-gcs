<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ScrollText } from '@lucide/vue'
import { StateView } from '@/ui'
import { SEVERITY_RANK, lastAt, useMessagesStore } from '@/stores/messages'
import type { Severity } from '@/services/gcsApi'

/** Vehicle messages, newest first. Repeats show a count instead of new lines. */
const { t } = useI18n()
const messages = useMessagesStore()

/** Messages rendered; the store keeps more. */
const SHOWN = 200
const shown = computed(() => messages.list.slice(0, SHOWN))

function tone(severity: Severity) {
  const rank = SEVERITY_RANK[severity]
  if (rank <= SEVERITY_RANK.error) return 'text-bad'
  if (rank === SEVERITY_RANK.warning) return 'text-warn'
  return 'text-fg'
}
function dot(severity: Severity) {
  const rank = SEVERITY_RANK[severity]
  if (rank <= SEVERITY_RANK.error) return 'bg-bad'
  if (rank === SEVERITY_RANK.warning) return 'bg-warn'
  if (rank === SEVERITY_RANK.notice) return 'bg-accent'
  return 'bg-fg-subtle'
}
const time = (unixMs: number) =>
  new Date(unixMs).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  })
</script>

<template>
  <StateView v-if="shown.length === 0" compact :title="t('live.messages.emptyTitle')">
    <template #icon><ScrollText class="size-5 text-fg-subtle" aria-hidden="true" /></template>
  </StateView>
  <ol
    v-else
    class="m-0 -mr-(--scrollbar) flex min-h-0 list-none flex-col scroll-y gap-0.5 p-0"
    data-testid="message-list"
    aria-live="polite"
  >
    <li
      v-for="m in shown"
      :key="m.seq"
      class="grid grid-cols-[auto_minmax(0,1fr)_auto] items-baseline gap-2 rounded-[calc(var(--r-sm)-2px)] px-1.5 py-1 text-body-sm"
      :title="t(`live.messages.severity.${m.severity}`)"
    >
      <span
        class="size-2 shrink-0 translate-y-[-1px] rounded-full"
        :class="dot(m.severity)"
        aria-hidden="true"
      />
      <span class="break-words" :class="tone(m.severity)">
        {{ m.text }}
        <span
          v-if="m.count > 1"
          class="tabular ml-1 rounded-pill bg-surface-3 px-1.5 text-caption font-semibold text-fg-muted"
          :aria-label="t('live.messages.repeated', { count: m.count })"
          >×{{ m.count }}</span
        >
      </span>
      <time class="tabular text-caption text-fg-subtle" :datetime="new Date(lastAt(m)).toISOString()">
        {{ time(lastAt(m)) }}
      </time>
    </li>
  </ol>
</template>
