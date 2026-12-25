<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Pause, Play, RotateCcw } from '@lucide/vue'
import { AppButton, StateView, TextField } from '@/ui'
import type { InspectedMessage, InspectedSource, MessageKey } from '@/services/inspectorApi'
import FieldValueView from './FieldValueView.vue'
import UnderscoreName from './UnderscoreName.vue'
import { useInspector } from './useInspector'

/**
 * Tools › MAVLink inspector: who sends messages, which ones and how often,
 * and the fields of the picked one. It only looks; nothing is sent, and
 * nothing is counted while the page is closed.
 */
const { t } = useI18n()
const { sources, detail, picked, paused, error, pick, clear } = useInspector()

const idOf = (s: Omit<MessageKey, 'message_id'>) =>
  `${s.direction}:${s.link_id}:${s.system_id}:${s.component_id}`

// ---- who -----------------------------------------------------------------------

const AUTOPILOT = 1
const sourceId = ref<string | null>(null)
const source = computed(() => sources.value.find((s) => idOf(s) === sourceId.value) ?? null)
/** The pilot picked a source or message: the page no longer picks one. */
const chosen = ref(false)
// Goes to the vehicle as soon as it is heard; until then the first source.
// A choice stays, also while its source is gone.
watch(sources, (all) => {
  if (chosen.value) return
  const vehicle = all.find((s) => s.direction === 'received' && s.component_id === AUTOPILOT)
  const first = vehicle ?? source.value ?? all[0]
  if (first) sourceId.value = idOf(first)
})

/** `MAV_TYPE_QUADROTOR` → `QUADROTOR`: MAVLink's own names, without the prefix. */
const short = (name: string | null) => name?.replace(/^MAV_(TYPE|AUTOPILOT|COMP_ID)_/, '') ?? null
const title = (s: InspectedSource) => {
  const address = `${s.system_id}:${s.component_id}`
  if (s.direction === 'sent') return `${address} ${t('tools.inspector.thisGcs')}`
  return [address, short(s.component)].filter(Boolean).join(' ')
}
const caption = (s: InspectedSource) =>
  [short(s.mav_type), short(s.autopilot)].filter(Boolean).join(', ') || t('tools.inspector.noHeartbeat')

function choose(s: InspectedSource) {
  chosen.value = true
  sourceId.value = idOf(s)
  // The same message from the other source, when it has it.
  const id = picked.value?.message_id
  const same = s.messages.find((m) => m.message_id === id)
  if (same) pickMessage(s, same)
  else pick(null)
}

// ---- which ---------------------------------------------------------------------

const search = ref('')
const messages = computed(() => {
  const all = source.value?.messages ?? []
  const text = search.value.trim().toUpperCase()
  return text === ''
    ? all
    : all.filter((m) => m.name?.includes(text) || String(m.message_id).startsWith(text))
})
const keyOf = (s: InspectedSource, m: InspectedMessage): MessageKey => ({
  direction: s.direction,
  link_id: s.link_id,
  system_id: s.system_id,
  component_id: s.component_id,
  message_id: m.message_id,
})
const isPicked = (m: InspectedMessage) =>
  picked.value?.message_id === m.message_id && idOf(picked.value) === sourceId.value
const nameOf = (m: InspectedMessage) => m.name ?? t('tools.inspector.unknown')
/** Kept, so the heading stays right while the message is not listed (cleared, source gone). */
const pickedName = ref('')
function pickMessage(s: InspectedSource | null, m: InspectedMessage) {
  if (!s) return
  chosen.value = true
  pickedName.value = nameOf(m)
  pick(keyOf(s, m))
}
/** Why no message is listed. */
const empty = computed(() => {
  if (source.value && search.value.trim()) return t('tools.inspector.noMatch')
  return sourceId.value === null ? t('tools.inspector.noMessages') : t('tools.inspector.silentSource')
})
const pickedMessage = computed(() => source.value?.messages.find(isPicked))

const rate = (m: InspectedMessage) => (m.rate_hz === null ? '—' : m.rate_hz.toFixed(1))
const age = (m: InspectedMessage) => `${(m.age_ms / 1000).toFixed(1)} ${t('units.s')}`

// ---- keyboard: one tab stop per list, arrows inside ----------------------------

const STEP: Record<string, number> = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }
function onKey<T>(event: KeyboardEvent, items: readonly T[], index: number, select: (item: T) => void) {
  const last = items.length - 1
  const step = STEP[event.key]
  const next =
    event.key === 'Home' ? 0 : event.key === 'End' ? last : step === undefined ? null : index + step
  const item = next === null ? undefined : items[Math.min(last, Math.max(0, next))]
  if (item === undefined) return
  event.preventDefault()
  const list = (event.currentTarget as HTMLElement).parentElement
  select(item)
  void nextTick(() => list?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus())
}
const sourceStop = computed(() =>
  Math.max(
    0,
    sources.value.findIndex((s) => idOf(s) === sourceId.value),
  ),
)
const messageStop = computed(() => Math.max(0, messages.value.findIndex(isPicked)))

/** A message's name gets the whole line; its numbers sit below, under the headings. */
const COLUMNS = 'grid grid-cols-4 gap-x-2'
const ROW =
  'min-h-hit rounded-sm px-2 text-left hover:bg-surface-2 aria-checked:bg-accent-soft aria-checked:hover:bg-accent-soft'
</script>

<template>
  <StateView v-if="error" kind="error" :title="t('tools.inspector.failed')" :description="error" />
  <div v-else class="flex flex-col gap-3" data-testid="inspector">
    <div class="flex items-end gap-3">
      <TextField
        v-model="search"
        class="w-56 xl:w-72"
        :label="t('tools.inspector.search')"
        :placeholder="t('tools.inspector.searchHint')"
        data-testid="inspector-search"
      />
      <p
        class="m-0 flex min-h-hit min-w-0 flex-1 items-center text-body-sm leading-tight"
        :class="paused ? 'font-medium text-warn' : 'text-fg-muted'"
        role="status"
        data-testid="inspector-state"
      >
        {{ paused ? t('tools.inspector.pausedNote') : t('tools.inspector.note') }}
      </p>
      <AppButton class="w-32" data-testid="inspector-pause" @click="paused = !paused">
        <template #icon>
          <component :is="paused ? Play : Pause" class="size-4 shrink-0" aria-hidden="true" />
        </template>
        {{ paused ? t('tools.inspector.resume') : t('tools.inspector.pause') }}
      </AppButton>
      <AppButton :disabled="paused" data-testid="inspector-clear" @click="clear">
        <template #icon><RotateCcw class="size-4 shrink-0" aria-hidden="true" /></template>
        {{ t('tools.inspector.clear') }}
      </AppButton>
    </div>

    <!-- Three lists of one height, each scrolling by itself. -->
    <div
      class="grid h-[calc(100dvh-15.5rem)] min-h-96 grid-cols-[12rem_minmax(0,1fr)_minmax(0,1fr)] gap-3 xl:grid-cols-[15rem_minmax(0,2fr)_minmax(0,3fr)]"
    >
      <section class="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3 shadow-sm">
        <h2 class="m-0 px-2 text-body-sm font-semibold">{{ t('tools.inspector.sources') }}</h2>
        <StateView
          v-if="sources.length === 0"
          compact
          :title="t('tools.inspector.nothing')"
          :description="t('tools.inspector.nothingHint')"
        />
        <div
          v-else
          class="flex min-h-0 flex-col scroll-y -mr-(--scrollbar) gap-0.5"
          role="radiogroup"
          :aria-label="t('tools.inspector.sources')"
        >
          <button
            v-for="(s, i) in sources"
            :key="idOf(s)"
            type="button"
            role="radio"
            :aria-checked="idOf(s) === sourceId"
            :tabindex="i === sourceStop ? 0 : -1"
            :class="ROW"
            class="flex flex-col py-1.5 leading-tight"
            :data-testid="`inspector-source-${idOf(s)}`"
            @click="choose(s)"
            @keydown="onKey($event, sources, i, choose)"
          >
            <span class="text-body-sm font-medium break-words">{{ title(s) }}</span>
            <span class="text-caption break-words text-fg-muted">{{ caption(s) }}</span>
            <span class="text-caption break-words text-fg-subtle">{{
              s.link_name ?? t('tools.inspector.linkGone')
            }}</span>
          </button>
        </div>
      </section>

      <section class="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3 shadow-sm">
        <h2 class="m-0 px-2 text-body-sm font-semibold">{{ t('tools.inspector.messages') }}</h2>
        <div :class="COLUMNS" class="border-b border-line px-2 pb-1 text-caption text-fg-muted">
          <span>{{ t('tools.inspector.number') }}</span>
          <span class="text-right">{{ t('tools.inspector.count') }}</span>
          <span class="text-right">{{ t('tools.inspector.rate') }}</span>
          <span class="text-right">{{ t('tools.inspector.age') }}</span>
        </div>
        <p v-if="messages.length === 0" class="m-0 px-2 text-body-sm text-fg-muted">
          {{ empty }}
        </p>
        <div
          v-else
          class="scroll-y -mr-(--scrollbar) flex min-h-0 flex-col"
          role="radiogroup"
          :aria-label="t('tools.inspector.messages')"
          data-testid="inspector-messages"
        >
          <button
            v-for="(m, i) in messages"
            :key="m.message_id"
            type="button"
            role="radio"
            :aria-checked="isPicked(m)"
            :aria-label="`${nameOf(m)} ${m.message_id}`"
            :tabindex="i === messageStop ? 0 : -1"
            :class="[ROW, COLUMNS, m.stopped ? 'text-fg-subtle' : '']"
            class="shrink-0 py-1 text-body-sm leading-tight"
            :data-testid="`inspector-message-${m.message_id}`"
            @click="pickMessage(source, m)"
            @keydown="onKey($event, messages, i, (next) => pickMessage(source, next))"
          >
            <span class="col-span-full break-words font-medium"><UnderscoreName :name="nameOf(m)" /></span>
            <span class="tabular-nums text-fg-subtle">{{ m.message_id }}</span>
            <span class="text-right tabular-nums">{{ m.count }}</span>
            <span class="text-right tabular-nums" data-testid="inspector-rate">{{ rate(m) }}</span>
            <span
              class="text-right tabular-nums"
              :class="m.stopped ? 'font-medium text-warn' : ''"
              data-testid="inspector-age"
              >{{ age(m) }}</span
            >
          </button>
        </div>
      </section>

      <section
        class="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3 shadow-sm"
        data-testid="inspector-detail"
      >
        <h2 class="m-0 break-words px-2 text-body-sm font-semibold">
          <UnderscoreName :name="picked ? pickedName : t('tools.inspector.fields')" />
        </h2>
        <p v-if="!picked" class="m-0 px-2 text-body-sm text-fg-muted">{{ t('tools.inspector.pickOne') }}</p>
        <p v-else-if="!detail" class="m-0 px-2 text-body-sm text-fg-muted">
          {{ t('tools.inspector.waiting') }}
        </p>
        <p v-else-if="detail.fields === null" class="m-0 px-2 text-body-sm text-warn">
          {{ t('tools.inspector.undecoded', { bytes: detail.payload_bytes }) }}
        </p>
        <!-- Keyed by message, so an opened list stays open while values update. -->
        <dl
          v-else
          :key="`${idOf(detail.key)}:${detail.key.message_id}`"
          class="scroll-y m-0 -mr-(--scrollbar) min-h-0 px-2 text-body-sm"
          :class="pickedMessage?.stopped ? 'text-fg-subtle' : ''"
          tabindex="0"
          :aria-label="t('tools.inspector.fields')"
        >
          <div
            v-for="f in detail.fields"
            :key="f.name"
            class="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-baseline gap-3 border-b border-line py-1.5 last:border-0"
            :data-field="f.name"
          >
            <dt class="break-words text-fg-muted"><UnderscoreName :name="f.name" /></dt>
            <dd class="m-0 min-w-0"><FieldValueView :value="f.value" /></dd>
          </div>
        </dl>
      </section>
    </div>
  </div>
</template>
