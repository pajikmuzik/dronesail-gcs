<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl } from '@/ui'
import { useVirtualRows } from '@/composables/useVirtualRows'
import { useLogViewStore } from '@/stores/logView'
import type { LogStoryEntry } from './logData'
import { lastAtOrBefore } from './logData'
import { logTime } from './logText'
import { TONE_DOT, storyText, storyTone } from './logStoryText'

/** Mode changes, arming, events and messages in time order; a tap goes there. */
const props = defineProps<{ story: readonly LogStoryEntry[] }>()
const { t } = useI18n()
const view = useLogViewStore()

/** Two lines of text and some room. */
const ROW_PX = 52

const filter = ref<'all' | 'problems'>('all')
const options = computed(() => [
  { value: 'all' as const, label: t('logs.events.all') },
  { value: 'problems' as const, label: t('logs.events.problems') },
])
const rows = computed(() =>
  filter.value === 'all' ? props.story : props.story.filter((e) => storyTone(e) !== 'neutral'),
)
/** The latest entry at the replay time. */
const current = computed(() => lastAtOrBefore(rows.value, view.time, (e) => e.time_s))

const list = ref<HTMLElement | null>(null)
const { range, totalHeight, offset, reset } = useVirtualRows(
  list,
  computed(() => rows.value.length),
  ROW_PX,
)
watch(filter, reset)
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-2">
    <SegmentedControl v-model="filter" :options="options" :label="t('logs.events.filter')" class="*:flex-1" />
    <p v-if="rows.length === 0" class="m-0 px-1 py-4 text-body-sm text-fg-muted">
      {{ t('logs.events.empty') }}
    </p>
    <div ref="list" class="-mr-(--scrollbar) min-h-0 flex-1 scroll-y" data-testid="log-events">
      <div class="relative" :style="{ height: `${totalHeight}px` }">
        <ol class="absolute inset-x-0 m-0 list-none p-0" :style="{ transform: `translateY(${offset}px)` }">
          <li v-for="(entry, i) in rows.slice(range.start, range.end)" :key="range.start + i">
            <button
              type="button"
              class="grid h-13 w-full grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-2 rounded-sm px-2 text-left text-body-sm hover:bg-surface-2"
              :class="{ 'bg-accent-soft': range.start + i === current }"
              :aria-current="range.start + i === current || undefined"
              @click="view.seek(entry.time_s)"
            >
              <span class="size-2 rounded-full" :class="TONE_DOT[storyTone(entry)]" aria-hidden="true" />
              <span class="line-clamp-2 leading-snug [overflow-wrap:anywhere]">{{ storyText(entry) }}</span>
              <span class="tabular text-caption text-fg-muted">{{ logTime(entry.time_s) }}</span>
            </button>
          </li>
        </ol>
      </div>
    </div>
  </div>
</template>
