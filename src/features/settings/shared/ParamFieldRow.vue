<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRight, X } from '@lucide/vue'
import { AppButton, HoldButton } from '@/ui'
import type { Param, ParamMeta } from '@/services/paramsApi'
import ParamValueField from '../parameters/ParamValueField.vue'
import { ARMED_HOLD_MS, useParamEdit } from '../parameters/useParamEdit'

/**
 * A settings card row: name and one status line on the left, the value field,
 * then a fixed-width column for Write (Hold when armed) and Undo, so nothing
 * moves when a draft appears. In a container narrower than 26rem the name and
 * status go on their own line above the field. Rules as in the Parameters table (`useParamEdit`).
 */
const props = defineProps<{
  param: Param
  meta: ParamMeta | undefined
  draft: string | undefined
  failed: boolean
  armed: boolean
  writing: boolean
  locked: boolean
  explain?: (value: number) => string | null
  explainTone?: 'muted' | 'warn'
  label?: string
  /** A line for this page in place of the metadata's description (e.g. a PWM band). */
  hint?: string
  active?: boolean
  /** What the mark of an active row means, for screen readers. */
  activeLabel?: string
  /** What else the same edit writes ("also pitch", Lock Roll/Pitch); said beside the change. */
  also?: string
}>()
const emit = defineEmits<{ draft: [text: string | null]; write: [value: number, held: boolean] }>()
const { t } = useI18n()

const id = useId()
const writeButton = ref<{ $el: HTMLElement } | null>(null)
const field = ref<{ focus: () => void } | null>(null)
const {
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

const label = computed(() => props.label || props.meta?.display_name || props.param.name)
/** The effect of the value being typed, else of the vehicle's value. */
const effect = computed(() => {
  if (!props.explain) return null
  const v = value.value ?? props.param.value
  return v === null ? null : props.explain(v)
})
</script>

<template>
  <!-- A container, so a narrow card (beside the RC bars) puts the name above the field. -->
  <div
    class="@container border-b border-line last:border-0"
    :data-active="active || undefined"
    :data-pending="pending || undefined"
    :data-testid="`param-field-${param.name}`"
  >
    <div
      class="grid grid-cols-[minmax(0,1fr)_6.5rem] items-center gap-x-3 gap-y-1.5 py-2 text-body-sm @min-[26rem]:grid-cols-[minmax(9.5rem,1fr)_minmax(8rem,15rem)_6.5rem]"
    >
      <!-- The negative margin lets a wrapped warning use the row's padding, so the row keeps its height. -->
      <div
        class="col-span-2 flex min-w-0 flex-col gap-0.5 leading-tight @min-[26rem]:col-span-1"
        :class="{ '@min-[26rem]:-my-1.5': !explain }"
      >
        <!-- When short of room the parameter name gives way before the label. -->
        <span class="flex min-w-0 items-baseline gap-2">
          <span class="max-w-full shrink-0 truncate font-medium" :title="meta?.description || undefined">{{
            label
          }}</span>
          <span
            v-if="label !== param.name"
            class="min-w-0 truncate font-mono text-caption text-fg-subtle"
            :title="param.name"
            >{{ param.name }}</span
          >
        </span>
        <!-- One line: the description, or what the edit will do. Only a warning may wrap, so it is never cut. -->
        <span
          :id="`${id}-line`"
          class="flex min-w-0 items-center gap-x-1.5 text-caption"
          :class="{ 'flex-wrap': pending && warnings.length > 0 }"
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
            <span v-if="also" class="shrink-0 text-fg-muted" data-testid="param-field-also">{{ also }}</span>
            <span v-if="armed" class="shrink-0 font-medium text-bad">{{ t('params.row.armed') }}</span>
            <span v-if="warnings.length > 0" class="min-w-0 text-pretty text-warn">{{
              warnings.join(' ')
            }}</span>
            <span v-else-if="meta?.reboot_required" class="truncate text-fg-muted">{{
              t('params.edit.rebootNote')
            }}</span>
          </template>
          <template v-else>
            <span class="truncate text-fg-subtle">{{ hint || meta?.description || '' }}</span>
          </template>
        </span>
        <!-- A warning is never cut short: it wraps instead. -->
        <span
          v-if="explain"
          class="text-caption"
          :class="explainTone === 'warn' ? 'font-medium text-pretty text-warn' : 'truncate text-fg-muted'"
          data-testid="param-field-effect"
          >{{ effect ?? '' }}</span
        >
      </div>

      <div class="min-w-0" @focusin="editing = true" @focusout="editing = false">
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
      </div>

      <div class="flex min-w-0 items-center gap-1">
        <template v-if="draft !== undefined">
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
        <!-- The live mark beside the field; a draft's Write button takes its place. -->
        <span
          v-else-if="active"
          class="ml-1 h-8 w-3 shrink-0 rounded-pill bg-accent"
          role="img"
          :aria-label="activeLabel"
          data-testid="param-field-mark"
        />
      </div>
    </div>
  </div>
</template>
