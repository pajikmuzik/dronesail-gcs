<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Check, LoaderCircle, Undo2 } from '@lucide/vue'
import { AppButton, HoldButton } from '@/ui'
import { ARMED_HOLD_MS } from '../parameters/useParamEdit'

/**
 * What happens to a change: written when let go, or waiting for a hold while
 * the vehicle is armed. One line of fixed height, so the canvas never moves.
 */
defineProps<{
  armed: boolean
  locked: boolean
  writing: boolean
  saved: boolean
  /** Changes that wait for the pilot. */
  waiting: number
  canUndo: boolean
}>()
const emit = defineEmits<{ write: [held: boolean]; discard: []; undo: [] }>()
const { t } = useI18n()
</script>

<template>
  <div
    class="flex h-hit items-center gap-2 text-body-sm"
    :class="waiting > 0 ? 'text-fg' : 'text-fg-muted'"
    data-testid="osd-change-bar"
  >
    <p class="m-0 flex min-w-0 flex-1 items-center gap-2" role="status">
      <template v-if="writing">
        <LoaderCircle class="size-4 shrink-0 animate-spin" aria-hidden="true" />
        {{ t('params.edit.writing') }}
      </template>
      <span v-else-if="waiting > 0" class="line-clamp-2 leading-tight" :class="armed ? 'text-bad' : ''">
        {{ t(armed ? 'fc.osd.change.waitingArmed' : 'fc.osd.change.waiting', { count: waiting }) }}
      </span>
      <span v-else-if="locked" class="line-clamp-2 leading-tight">{{ t('fc.osd.change.locked') }}</span>
      <template v-else-if="saved">
        <Check class="size-4 shrink-0 text-ok" aria-hidden="true" />
        {{ t('fc.osd.change.saved') }}
      </template>
      <span v-else class="line-clamp-2 leading-tight">{{
        t(armed ? 'fc.osd.change.hintArmed' : 'fc.osd.change.hint')
      }}</span>
    </p>
    <template v-if="waiting > 0">
      <AppButton variant="ghost" data-testid="osd-discard" @click="emit('discard')">
        {{ t('fc.osd.change.discard') }}
      </AppButton>
      <HoldButton
        v-if="armed"
        class="min-w-36"
        :label="t('params.row.hold')"
        :hold-ms="ARMED_HOLD_MS"
        :disabled="locked || writing"
        data-testid="osd-write-hold"
        @confirm="emit('write', true)"
      />
      <AppButton
        v-else
        variant="primary"
        class="min-w-36"
        :disabled="locked || writing"
        data-testid="osd-write"
        @click="emit('write', false)"
      >
        {{ t('params.row.write') }}
      </AppButton>
    </template>
    <AppButton v-else :disabled="!canUndo || locked || writing" data-testid="osd-undo" @click="emit('undo')">
      <template #icon><Undo2 class="size-4" aria-hidden="true" /></template>
      {{ t('fc.osd.change.undo') }}
    </AppButton>
  </div>
</template>
