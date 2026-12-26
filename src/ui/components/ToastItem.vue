<script setup lang="ts">
import { X, CircleCheck, CircleAlert, TriangleAlert, Info } from '@lucide/vue'
import { useI18n } from 'vue-i18n'
import type { Toast } from '../toasts'
import AppButton from './AppButton.vue'

defineProps<{ toast: Toast }>()
const emit = defineEmits<{ dismiss: [] }>()
const { t } = useI18n()
function act(run: () => void) {
  emit('dismiss')
  run()
}
const icon = { ok: CircleCheck, bad: CircleAlert, warn: TriangleAlert, info: Info } as const
const iconClass = { ok: 'text-ok', bad: 'text-bad', warn: 'text-warn', info: 'text-accent' } as const
</script>

<template>
  <div
    :role="toast.tone === 'bad' ? 'alert' : 'status'"
    class="pointer-events-auto flex items-start gap-3 rounded-md bg-surface px-4 py-2 shadow-lg"
  >
    <component
      :is="icon[toast.tone]"
      class="mt-0.5 size-5 shrink-0"
      :class="iconClass[toast.tone]"
      aria-hidden="true"
    />
    <div class="min-w-0 flex-1" data-selectable>
      <p class="m-0 text-body-sm leading-snug font-semibold">{{ toast.title }}</p>
      <p v-if="toast.description" class="m-0 text-body-sm leading-snug text-fg-muted">
        {{ toast.description }}
      </p>
      <AppButton v-if="toast.action" class="mt-2" @click="act(toast.action.run)">{{
        toast.action.label
      }}</AppButton>
    </div>
    <button
      type="button"
      class="-my-1 -mr-3 inline-flex size-hit shrink-0 items-center justify-center rounded-sm text-fg-muted hover:bg-surface-2"
      :aria-label="t('common.dismiss')"
      @click="emit('dismiss')"
    >
      <X class="size-4" aria-hidden="true" />
    </button>
  </div>
</template>
