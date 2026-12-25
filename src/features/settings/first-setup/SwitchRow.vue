<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { AppButton, SelectField } from '@/ui'
import type { SwitchPosition } from './switches'

/** One switch: its channel from a list or by moving it, and where it is now. */
defineProps<{
  label: string
  hint: string
  channel: number | null
  channels: readonly { value: string; label: string }[]
  position: SwitchPosition | null
  live: boolean
  listening: boolean
  testid: string
}>()
const emit = defineEmits<{ pick: [channel: number]; listen: [] }>()
const { t } = useI18n()
</script>

<template>
  <div
    class="grid items-center gap-x-5 gap-y-2 border-b border-line py-3 last:border-0 lg:grid-cols-[minmax(0,1fr)_14rem_12rem_6rem]"
    :data-testid="testid"
  >
    <span class="flex min-w-0 flex-col">
      <span class="text-body-sm font-semibold">{{ label }}</span>
      <span class="text-body-sm text-fg-muted">{{ hint }}</span>
    </span>
    <SelectField
      :model-value="channel === null ? undefined : String(channel)"
      :label="label"
      hide-label
      :options="channels"
      :placeholder="t('firstSetup.choose')"
      @update:model-value="(v) => v && emit('pick', Number(v))"
    />
    <AppButton
      block
      :disabled="!live"
      :aria-pressed="listening"
      :data-testid="`${testid}-find`"
      @click="emit('listen')"
    >
      {{ t(listening ? 'firstSetup.switches.moveIt' : 'firstSetup.switches.find') }}
    </AppButton>
    <span class="text-right text-body-sm font-semibold tabular-nums" :data-testid="`${testid}-position`">{{
      position ? t(`firstSetup.switches.position.${position}`) : '—'
    }}</span>
  </div>
</template>
