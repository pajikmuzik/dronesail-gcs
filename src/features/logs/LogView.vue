<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ArrowLeft, PanelLeft } from '@lucide/vue'
import { IconButton, SegmentedControl } from '@/ui'
import { useLogViewStore } from '@/stores/logView'
import EventList from './EventList.vue'
import FieldPicker from './FieldPicker.vue'
import LogExport from './LogExport.vue'
import LogPlots from './LogPlots.vue'
import { logStory } from './logData'
import { logsRoute } from './logRoute'
import { dateTime, fileSize } from './logText'

/** The opened log: its header, the field and event lists, and the plots. */
const { t } = useI18n()
const router = useRouter()
const view = useLogViewStore()

const summary = computed(() => view.log?.summary ?? null)
const story = computed(() => (summary.value ? logStory(summary.value) : []))

const panel = ref(true)
const tab = ref<'fields' | 'events'>('fields')
const tabs = computed(() => [
  { value: 'fields' as const, label: t('logs.view.fields') },
  { value: 'events' as const, label: t('logs.view.events') },
])

/** What is known about the log, e.g. "Started 22/12/2026, 15:13", "4.6.2". */
const facts = computed(() => {
  const s = summary.value
  if (!s) return []
  return [
    s.start_unix_ms === null ? null : t('logs.view.started', { date: dateTime(s.start_unix_ms) }),
    s.firmware,
  ].filter((x) => x !== null)
})

// A large log takes memory in the core; it is let go when the view is left.
onUnmounted(() => view.close())
</script>

<template>
  <div v-if="summary" class="flex h-full min-h-0 flex-col gap-2 rounded-md bg-surface p-3 shadow-sm">
    <header class="flex shrink-0 items-center gap-2">
      <IconButton
        :label="t('logs.view.back')"
        shortcut="Esc"
        data-testid="log-back"
        @click="router.push(logsRoute(view.origin))"
      >
        <ArrowLeft class="size-5" aria-hidden="true" />
      </IconButton>
      <div class="flex min-w-0 flex-1 flex-col">
        <h1 class="m-0 truncate text-body font-semibold">{{ summary.name }}</h1>
        <p class="m-0 flex gap-3 overflow-hidden text-caption whitespace-nowrap text-fg-muted">
          <span v-for="fact in facts" :key="fact" class="truncate">{{ fact }}</span>
          <span v-if="summary.damaged_bytes > 0" class="shrink-0 text-warn">
            {{ t('logs.view.damaged', { size: fileSize(summary.damaged_bytes) }) }}
          </span>
        </p>
      </div>
      <IconButton
        :label="t('logs.view.panel')"
        :pressed="panel"
        data-testid="log-panel-toggle"
        @click="panel = !panel"
      >
        <PanelLeft class="size-5" aria-hidden="true" />
      </IconButton>
      <LogExport :messages="summary.messages" />
    </header>
    <div class="flex min-h-0 flex-1 gap-3">
      <div v-if="panel" class="flex w-56 shrink-0 flex-col gap-2 xl:w-64">
        <SegmentedControl v-model="tab" :options="tabs" :label="t('logs.view.panel')" class="*:flex-1" />
        <FieldPicker v-if="tab === 'fields'" :messages="summary.messages" />
        <EventList v-else :story="story" />
      </div>
      <LogPlots />
    </div>
  </div>
</template>
