<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { ArrowRight } from '@lucide/vue'
import { useParamMetaStore } from '@/stores/paramMeta'
import { formatWithUnit, listedOptions, metaWarnings } from '../parameters/paramView'
import type { ReviewRow } from './useReviewedWrites'

/** The rows of a reviewed batch: a tick, the name, and old → new. Writes nothing. */
const props = defineProps<{
  rows: readonly ReviewRow[]
  ticked: ReadonlySet<string>
  disabled: boolean
  /** Test ids are `<testid>-row-<parameter>`. */
  testid: string
}>()
const emit = defineEmits<{ tick: [name: string, on: boolean] }>()
const { t } = useI18n()
const metaStore = useParamMetaStore()

const label = (row: ReviewRow) => metaStore.of(row.name)?.display_name || row.name
/** The option's name where the parameter is a choice, else the number with its unit. */
function show(row: ReviewRow, value: number | null): string {
  const meta = metaStore.of(row.name)
  const option = listedOptions(meta).find((o) => o.value === value)?.label
  return option ?? formatWithUnit(value, row.param.param_type !== 'float', meta?.units)
}
function warning(row: ReviewRow): string | null {
  const meta = metaStore.of(row.name)
  return metaWarnings(row.value, meta).outOfRange
    ? t('params.edit.warn.outOfRange', { min: meta?.min, max: meta?.max })
    : null
}
</script>

<template>
  <label
    v-for="row in props.rows"
    :key="row.name"
    class="grid min-h-hit cursor-pointer grid-cols-[1.25rem_minmax(0,1fr)_minmax(12rem,18rem)] items-center gap-x-3 border-b border-line py-1 text-body-sm last:border-0"
    :data-testid="`${testid}-row-${row.name}`"
  >
    <input
      type="checkbox"
      class="size-5 cursor-pointer accent-[var(--accent)]"
      :checked="ticked.has(row.name)"
      :disabled="disabled"
      @change="emit('tick', row.name, ($event.target as HTMLInputElement).checked)"
    />
    <span class="flex min-w-0 flex-col leading-tight">
      <span class="truncate font-medium">{{ label(row) }}</span>
      <span class="truncate font-mono text-caption text-fg-subtle">{{ row.name }}</span>
      <span v-if="warning(row)" class="text-caption text-warn">{{ warning(row) }}</span>
    </span>
    <span class="flex items-center justify-end gap-2 text-right tabular-nums">
      <span class="text-fg-muted">{{ show(row, row.param.value) }}</span>
      <ArrowRight class="size-3.5 shrink-0 text-fg-subtle" :aria-label="t('params.edit.change')" />
      <span :class="ticked.has(row.name) ? 'font-semibold text-accent' : 'text-fg-muted'">{{
        show(row, row.value)
      }}</span>
    </span>
  </label>
</template>
