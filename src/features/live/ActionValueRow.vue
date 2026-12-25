<script setup lang="ts">
import { AppButton, HoldButton, NumberField } from '@/ui'

/**
 * The body of an action dialog for a value (takeoff altitude, new altitude, new
 * speed): the field and its go button on one row. With `hold`, the button
 * must be held (takeoff). With `note`, the value comes from a vehicle
 * parameter and the field is replaced by the note (Plane uses TKOFF_ALT).
 */
defineProps<{
  label: string
  fieldLabel: string
  unit: string
  min: number
  max?: number
  step?: number
  hold: boolean
  note?: string
  disabled: boolean
  loading?: boolean
}>()
const value = defineModel<number | null>({ required: true })
const emit = defineEmits<{ go: [] }>()
</script>

<template>
  <div class="grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] items-end gap-2">
    <NumberField
      v-if="!note"
      v-model="value"
      :label="fieldLabel"
      :unit="unit"
      :min="min"
      :max="max"
      :step="step"
    />
    <p v-else class="m-0 self-center text-caption text-fg-muted">{{ note }}</p>
    <HoldButton
      v-if="hold"
      :label="label"
      tone="primary"
      data-testid="action-go"
      :disabled="disabled || loading"
      @confirm="emit('go')"
    />
    <AppButton
      v-else
      data-testid="action-go"
      :disabled="disabled"
      :loading="loading"
      class="whitespace-normal!"
      @click="emit('go')"
    >
      {{ label }}
    </AppButton>
  </div>
</template>
