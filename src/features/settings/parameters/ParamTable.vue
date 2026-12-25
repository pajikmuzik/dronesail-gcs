<script setup lang="ts">
import { computed, ref, toRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useVirtualRows } from '@/composables/useVirtualRows'
import type { Param, ParamMeta } from '@/services/paramsApi'
import ParamRow from './ParamRow.vue'

/**
 * Parameter table, edited in place. Only the rows near the viewport are in
 * the DOM (about 20 of ~1400), so scrolling and filtering stay instant;
 * typed values live in the store's drafts, not in the rows.
 */
const props = defineProps<{
  rows: Param[]
  hasDefaults: boolean
  emptyText: string
  meta: ReadonlyMap<string, ParamMeta>
  favourites: ReadonlySet<string>
  drafts: ReadonlyMap<string, string>
  /** Drafts whose last write failed. */
  failed: ReadonlySet<string>
  /** Values of a compared `.param` file; `null` hides the file column. */
  fileValues: ReadonlyMap<string, number> | null
  armed: boolean
  /** The parameter being written, if any. */
  writing: string | null
  /** Writing is not possible now. */
  locked: boolean
  /**
   * What the pilot chose to see (vehicle, group, filter, search). The table
   * goes back to the top only when this changes: values arriving from the
   * vehicle or a write rebuild `rows` too, and must not move the scroll.
   */
  view: string
}>()
const emit = defineEmits<{
  draft: [name: string, text: string | null]
  write: [name: string, value: number, held: boolean]
  toggleFavourite: [name: string]
}>()
const { t } = useI18n()

/** Two text lines plus padding; fits the 44 px value field. */
const ROW_HEIGHT = 56
const scroller = ref<HTMLElement | null>(null)
const count = computed(() => props.rows.length)
const { range, totalHeight, offset, reset } = useVirtualRows(scroller, count, ROW_HEIGHT)
const visible = computed(() =>
  props.rows.slice(range.value.start, range.value.end).map((p, i) => ({ p, row: range.value.start + i })),
)
watch(toRef(props, 'view'), () => reset())

/** Star, name, value, [file], then the default (Write and Undo while editing). */
const columns = computed(() =>
  props.fileValues !== null
    ? 'grid-cols-[2.75rem_minmax(0,1fr)_11rem_6.5rem_7.5rem] xl:grid-cols-[2.75rem_minmax(0,1fr)_13rem_7rem_8rem]'
    : 'grid-cols-[2.75rem_minmax(0,1fr)_11rem_7.5rem] xl:grid-cols-[2.75rem_minmax(0,1fr)_13rem_8rem]',
)
</script>

<template>
  <div
    role="table"
    class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-md bg-surface shadow-[inset_0_0_0_1px_var(--line)]"
    :aria-rowcount="rows.length + 1"
    :aria-label="t('params.table.label')"
  >
    <div role="rowgroup" class="border-b border-line">
      <div
        role="row"
        aria-rowindex="1"
        class="grid h-9 items-center gap-3 pr-5 text-label font-medium text-fg-muted"
        :class="columns"
      >
        <!-- sr-only would take the label out of the grid and shift every column. -->
        <span role="columnheader"
          ><span class="sr-only">{{ t('params.groups.favourites') }}</span></span
        >
        <span role="columnheader">{{ t('params.table.name') }}</span>
        <span role="columnheader" class="pl-3">{{ t('params.table.value') }}</span>
        <span v-if="fileValues" role="columnheader" class="text-right">{{ t('params.table.file') }}</span>
        <span role="columnheader" class="text-right">{{
          hasDefaults ? t('params.table.default') : t('params.table.actions')
        }}</span>
      </div>
    </div>
    <div ref="scroller" role="rowgroup" class="scroll-y relative min-h-0 flex-1">
      <p v-if="rows.length === 0" class="m-0 px-4 py-6 text-body-sm text-fg-muted">{{ emptyText }}</p>
      <div :style="{ height: `${totalHeight}px` }">
        <div :style="{ transform: `translateY(${offset}px)` }">
          <ParamRow
            v-for="{ p, row } in visible"
            :key="p.index"
            :class="[columns, row % 2 === 1 ? 'bg-surface-2/30' : '']"
            :style="{ height: `${ROW_HEIGHT}px` }"
            :aria-rowindex="row + 2"
            :param="p"
            :meta="meta.get(p.name)"
            :draft="drafts.get(p.name)"
            :failed="failed.has(p.name)"
            :armed="armed"
            :writing="writing === p.name"
            :locked="locked || (writing !== null && writing !== p.name)"
            :favourite="favourites.has(p.name)"
            :file-value="fileValues?.get(p.name)"
            :show-file="fileValues !== null"
            :has-defaults="hasDefaults"
            @draft="(text) => emit('draft', p.name, text)"
            @write="(value, held) => emit('write', p.name, value, held)"
            @toggle-favourite="emit('toggleFavourite', p.name)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
