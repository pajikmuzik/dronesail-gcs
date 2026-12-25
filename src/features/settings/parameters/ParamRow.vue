<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRight, Star, X } from '@lucide/vue'
import { AppButton, HoldButton } from '@/ui'
import type { Param, ParamMeta } from '@/services/paramsApi'
import ParamValueField from './ParamValueField.vue'
import { formatWithUnit, isChanged, sameValue, valueText } from './paramView'
import { ARMED_HOLD_MS, useParamEdit } from './useParamEdit'

/**
 * One parameter, edited where it is shown (ADR 0007). Typing makes a draft
 * and the row shows `old → new`. On a disarmed vehicle the draft is written
 * as soon as the pilot is done with it: Enter, an option picked, or focus
 * leaving the field. A draft with a warning waits for Write, and on an armed
 * vehicle every draft waits for a 1.5 s hold. The rules live in
 * `useParamEdit`, shared with the settings cards.
 */
const props = defineProps<{
  param: Param
  meta: ParamMeta | undefined
  /** Text typed but not written; `undefined` when the field shows the vehicle's value. */
  draft: string | undefined
  /** The last write of this draft failed: it waits for Write, it is not retried on every blur. */
  failed: boolean
  armed: boolean
  /** This row's write is running. */
  writing: boolean
  /** Writing is not possible now (another write runs, no live vehicle). */
  locked: boolean
  favourite: boolean
  /** The value in a compared `.param` file, if any. */
  fileValue: number | undefined
  showFile: boolean
  hasDefaults: boolean
}>()
const emit = defineEmits<{
  draft: [text: string | null]
  write: [value: number, held: boolean]
  toggleFavourite: []
}>()
const { t } = useI18n()

const id = useId()
const writeButton = ref<{ $el: HTMLElement } | null>(null)
const field = ref<{ focus: () => void } | null>(null)
const {
  integer,
  units,
  text,
  value,
  choosing,
  problem,
  readOnly,
  pending,
  warnings,
  editing,
  needsButton,
  describe,
  finish,
  cancel,
  write,
} = useParamEdit(
  props,
  { draft: (text) => emit('draft', text), write: (value, held) => emit('write', value, held) },
  { field, writeButton },
)

const fileDiffers = computed(() => props.fileValue !== undefined && !sameValue(props.fileValue, props.param))

/** Taking the file's value is a pick, like choosing an option. */
function useFileValue() {
  if (props.fileValue === undefined) return
  emit('draft', valueText(props.fileValue, integer.value, props.meta))
  void finish('pick')
}
</script>

<template>
  <div
    role="row"
    class="grid items-center gap-3 border-b border-line pr-2.5 text-body-sm"
    :class="pending ? 'bg-accent-soft/40' : ''"
    :data-pending="pending || undefined"
    data-testid="param-row"
  >
    <span role="cell" class="flex h-full items-center justify-center">
      <button
        type="button"
        class="inline-flex size-hit items-center justify-center rounded-sm text-fg-subtle hover:text-accent"
        :aria-pressed="favourite"
        :aria-label="
          favourite
            ? t('params.table.unstar', { name: param.name })
            : t('params.table.star', { name: param.name })
        "
        data-testid="param-star"
        @click="emit('toggleFavourite')"
      >
        <Star class="size-4" :class="favourite ? 'fill-accent text-accent' : ''" aria-hidden="true" />
      </button>
    </span>

    <!-- Name and display name, then one line: the description, or what the edit will do. -->
    <span role="cell" class="flex min-w-0 flex-col justify-center leading-tight">
      <span class="flex min-w-0 items-baseline gap-2">
        <span
          class="size-1.5 shrink-0 self-center rounded-full"
          :class="isChanged(param) ? 'bg-accent' : 'bg-transparent'"
          aria-hidden="true"
        />
        <span class="shrink-0 font-semibold" :title="param.name">{{ param.name }}</span>
        <span v-if="meta?.display_name" class="min-w-0 truncate text-fg-muted">{{ meta.display_name }}</span>
        <span v-if="isChanged(param)" class="sr-only">{{ t('params.table.changed') }}</span>
      </span>
      <span
        :id="`${id}-line`"
        class="mt-1 flex min-w-0 items-center gap-1.5 pl-3.5 text-caption"
        aria-live="polite"
      >
        <template v-if="choosing > 0">
          <span class="truncate text-fg-muted">{{ t('params.row.choose', { count: choosing }) }}</span>
        </template>
        <template v-else-if="draft !== undefined && problem">
          <span class="truncate text-bad">{{ problem }}</span>
        </template>
        <template v-else-if="draft !== undefined && readOnly">
          <span class="truncate text-warn">{{ t('params.edit.readOnly') }}</span>
        </template>
        <template v-else-if="pending">
          <span class="shrink-0 tabular-nums text-fg-muted">{{ describe(param.value) }}</span>
          <ArrowRight class="size-3.5 shrink-0 text-fg-muted" :aria-label="t('params.edit.change')" />
          <span class="shrink-0 font-semibold tabular-nums text-accent">{{ describe(value) }}</span>
          <span v-if="armed" class="shrink-0 font-medium text-bad">{{ t('params.row.armed') }}</span>
          <span v-if="warnings.length > 0" class="truncate text-warn">{{ warnings.join(' ') }}</span>
          <span v-else-if="meta?.reboot_required" class="truncate text-fg-muted">{{
            t('params.edit.rebootNote')
          }}</span>
        </template>
        <template v-else>
          <span class="truncate text-fg-subtle">{{ meta?.description || '' }}</span>
        </template>
      </span>
    </span>

    <span role="cell" class="min-w-0" @focusin="editing = true" @focusout="editing = false">
      <ParamValueField
        ref="field"
        v-model="text"
        :label="t('params.row.valueOf', { name: param.name })"
        :type="param.param_type"
        :meta="meta"
        :invalid="!!problem"
        :changed="pending"
        :disabled="readOnly || writing"
        :describedby="`${id}-line`"
        @commit="finish('enter')"
        @pick="finish('pick')"
        @leave="finish('leave')"
        @cancel="cancel"
      />
    </span>

    <span v-if="showFile" role="cell" class="min-w-0 text-right">
      <button
        v-if="fileValue !== undefined"
        type="button"
        class="min-h-hit w-full truncate rounded-sm px-1 text-right tabular-nums hover:bg-surface-2"
        :class="fileDiffers ? 'font-semibold text-warn' : 'text-fg-muted'"
        :aria-label="t('params.row.useFile', { value: describe(fileValue) })"
        data-testid="param-file-value"
        @click="useFileValue"
      >
        {{ formatWithUnit(fileValue, integer, units) }}
      </button>
      <span v-else class="text-fg-subtle"
        >—<span class="sr-only"> {{ t('params.table.notInFile') }}</span></span
      >
    </span>

    <!-- The default, or Write and Undo while a draft exists: one column of
         fixed width, so nothing moves when a draft appears. -->
    <span role="cell" class="flex min-w-0 items-center gap-1">
      <span
        v-if="draft === undefined && hasDefaults"
        class="flex-1 truncate text-right tabular-nums text-fg-muted"
        :title="describe(param.default_value)"
        >{{ formatWithUnit(param.default_value, integer, units) }}</span
      >
      <template v-else-if="draft !== undefined">
        <template v-if="needsButton">
          <HoldButton
            v-if="armed"
            ref="writeButton"
            class="min-w-0 flex-1"
            :label="t('params.row.hold')"
            :hold-ms="ARMED_HOLD_MS"
            :disabled="locked || writing"
            data-testid="param-write-hold"
            @confirm="write(true)"
          />
          <AppButton
            v-else
            ref="writeButton"
            variant="primary"
            class="min-w-0 flex-1 px-2!"
            :loading="writing"
            :disabled="locked || writing"
            data-testid="param-write"
            @click="write()"
          >
            {{ t('params.row.write') }}
          </AppButton>
        </template>
        <span v-else-if="writing" class="flex-1 truncate text-right text-fg-muted">{{
          t('params.edit.writing')
        }}</span>
        <span v-else class="flex-1" />
        <!-- Kept out of the Tab order (Escape does the same) and keeps focus
             in the field, so pressing it never counts as leaving the field. -->
        <button
          type="button"
          tabindex="-1"
          class="inline-flex size-hit shrink-0 items-center justify-center rounded-sm text-fg-muted hover:bg-surface-2 hover:text-fg"
          :aria-label="t('params.row.cancel', { name: param.name })"
          :disabled="writing"
          data-testid="param-cancel"
          @mousedown.prevent
          @click="cancel"
        >
          <X class="size-4" aria-hidden="true" />
        </button>
      </template>
    </span>
  </div>
</template>
