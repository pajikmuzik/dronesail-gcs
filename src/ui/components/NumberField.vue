<script setup lang="ts">
import { useId } from 'vue'
import { NumberFieldDecrement, NumberFieldIncrement, NumberFieldInput, NumberFieldRoot } from 'reka-ui'
import { Minus, Plus } from '@lucide/vue'
import { useI18n } from 'vue-i18n'
import FieldShell, { type HideLabel } from './FieldShell.vue'

/** Numeric input with optional unit and range; `null` means "no value". */
withDefaults(
  defineProps<{
    label: string
    min?: number
    max?: number
    step?: number
    unit?: string
    hint?: string
    error?: string
    hideLabel?: HideLabel
  }>(),
  {
    min: undefined,
    max: undefined,
    step: 1,
    unit: undefined,
    hint: undefined,
    error: undefined,
    hideLabel: false,
  },
)
const model = defineModel<number | null>({ required: true })
const id = useId()
const { t } = useI18n()

function onUpdate(value: number | undefined) {
  model.value = value === undefined || Number.isNaN(value) ? null : value
}
</script>

<template>
  <FieldShell :id="id" :label="label" :hint="hint" :error="error" :hide-label="hideLabel">
    <NumberFieldRoot
      :id="id"
      :model-value="model ?? undefined"
      :min="min"
      :max="max"
      :step="step"
      :format-options="{ useGrouping: false, maximumFractionDigits: 6 }"
      class="flex min-h-hit items-stretch overflow-hidden rounded-sm bg-surface-2 shadow-[inset_0_0_0_1px_var(--line)]"
      @update:model-value="onUpdate"
    >
      <NumberFieldDecrement
        class="w-hit shrink-0 text-fg-muted hover:bg-surface-3"
        :aria-label="t('common.decrease')"
      >
        <Minus class="mx-auto size-4" aria-hidden="true" />
      </NumberFieldDecrement>
      <NumberFieldInput
        class="tabular min-w-0 flex-1 bg-transparent text-center text-body-sm text-fg outline-none"
      />
      <span v-if="unit" class="flex items-center pr-2 text-label text-fg-muted">{{ unit }}</span>
      <NumberFieldIncrement
        class="w-hit shrink-0 text-fg-muted hover:bg-surface-3"
        :aria-label="t('common.increase')"
      >
        <Plus class="mx-auto size-4" aria-hidden="true" />
      </NumberFieldIncrement>
    </NumberFieldRoot>
  </FieldShell>
</template>
