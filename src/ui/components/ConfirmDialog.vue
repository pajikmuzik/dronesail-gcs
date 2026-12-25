<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import AppDialog from './AppDialog.vue'
import AppButton from './AppButton.vue'
import HoldButton from './HoldButton.vue'

/**
 * Confirmation for dangerous actions. With `holdMs` set, the confirm button
 * must be held (used for force arm).
 */
const props = withDefaults(
  defineProps<{
    title: string
    description: string
    confirmLabel: string
    cancelLabel?: string
    tone?: 'default' | 'danger'
    holdMs?: number
  }>(),
  { cancelLabel: undefined, tone: 'default', holdMs: undefined },
)
const open = defineModel<boolean>('open', { required: true })
const emit = defineEmits<{ confirm: [] }>()
const { t } = useI18n()

function confirm() {
  open.value = false
  emit('confirm')
}
</script>

<template>
  <AppDialog v-model:open="open" :title="title" :description="description" width="sm">
    <slot />
    <template #footer>
      <AppButton variant="ghost" @click="open = false">{{
        props.cancelLabel ?? t('common.cancel')
      }}</AppButton>
      <HoldButton v-if="holdMs" :label="confirmLabel" :hold-ms="holdMs" @confirm="confirm" />
      <AppButton v-else :variant="tone === 'danger' ? 'danger' : 'primary'" @click="confirm">
        {{ confirmLabel }}
      </AppButton>
    </template>
  </AppDialog>
</template>
