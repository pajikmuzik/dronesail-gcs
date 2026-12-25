<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

/**
 * One telemetry value. Honest by construction:
 * - `null`/`undefined` renders "—" (never 0);
 * - when `ageMs` exceeds `staleAfterMs` the tile dims and shows the age;
 * - text is never cut off: a long label, value or sub line wraps, and the
 *   tiles of a grid row stretch to the tallest one.
 */
const props = withDefaults(
  defineProps<{
    label: string
    value: string | number | null | undefined
    unit?: string
    sub?: string
    status?: 'ok' | 'warn' | 'bad'
    /** Milliseconds since this value was last updated; `null` if never. */
    ageMs?: number | null
    staleAfterMs?: number
  }>(),
  { unit: undefined, sub: undefined, status: undefined, ageMs: null, staleAfterMs: 2000 },
)

const { t } = useI18n()
const NBSP = '\u00a0'

const hasValue = computed(() => props.value !== null && props.value !== undefined && props.value !== '')
const display = computed(() => (hasValue.value ? String(props.value) : '—'))
/** Long values (e.g. "RTK fixed") use a smaller size so they stay on one line. */
const LONG_VALUE_CHARS = 7
const long = computed(() => display.value.length > LONG_VALUE_CHARS)
const stale = computed(() => hasValue.value && props.ageMs !== null && props.ageMs > props.staleAfterMs)
const ageLabel = computed(() =>
  props.ageMs === null ? '' : t('tile.age', { seconds: Math.round(props.ageMs / 1000) }),
)
const dotClass = computed(() =>
  props.status ? { ok: 'bg-ok', warn: 'bg-warn', bad: 'bg-bad' }[props.status] : '',
)
</script>

<template>
  <div
    class="min-w-0 rounded-tile bg-surface-2 px-3 py-2 transition-opacity duration-[var(--dur-base)]"
    :class="stale ? 'opacity-55' : ''"
    :data-stale="stale || undefined"
    :data-empty="!hasValue || undefined"
  >
    <div class="flex items-start justify-between gap-2 text-label text-fg-muted">
      <span class="min-w-0 [overflow-wrap:anywhere]">{{ label }}</span>
      <span v-if="stale" class="tabular shrink-0 text-caption">{{ ageLabel }}</span>
      <span
        v-else-if="status && hasValue"
        class="size-2 shrink-0 rounded-full"
        :class="dotClass"
        aria-hidden="true"
      />
    </div>
    <div
      class="tabular mt-0.5 flex flex-wrap min-h-[var(--fs-value)] items-baseline leading-none font-semibold [overflow-wrap:anywhere]"
      :class="[hasValue ? 'text-fg' : 'text-fg-subtle', long ? 'text-title-sm' : 'text-value']"
    >
      {{ display
      }}<span v-if="unit && hasValue" class="ml-1 text-label font-medium text-fg-muted">{{ unit }}</span>
    </div>
    <!-- An empty sub ('') keeps the line, so tiles in a grid stay one height. -->
    <div v-if="sub !== undefined" class="mt-0.5 text-caption text-fg-muted [overflow-wrap:anywhere]">
      {{ sub || NBSP }}
    </div>
  </div>
</template>
