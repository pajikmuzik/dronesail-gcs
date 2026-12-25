<script setup lang="ts">
import {
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  DialogClose,
} from 'reka-ui'
import { X } from '@lucide/vue'
import { useI18n } from 'vue-i18n'

/**
 * Modal dialog with focus trap, Esc to close and focus return (Reka UI). A
 * `required` one closes only through its own buttons.
 */
const props = withDefaults(
  defineProps<{ title: string; description?: string; width?: 'sm' | 'md' | 'lg'; required?: boolean }>(),
  { description: undefined, width: 'md', required: false },
)
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()

function keepIfRequired(event: Event) {
  if (props.required) event.preventDefault()
}

/** Messages lie above the dialog: dismissing one must not close it as well. */
function keepForToasts(event: CustomEvent<{ originalEvent: Event }>) {
  keepIfRequired(event)
  const { target } = event.detail.originalEvent
  if (target instanceof Element && target.closest('[data-toasts]')) event.preventDefault()
}
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-[var(--z-dialog)] bg-scrim backdrop-blur-[2px]" />
      <DialogContent
        data-modal
        class="fixed top-1/2 left-1/2 z-[var(--z-dialog)] flex max-h-[85vh] w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-4 rounded-md bg-surface p-6 shadow-lg"
        :class="{ sm: 'max-w-sm', md: 'max-w-lg', lg: 'max-w-2xl' }[width]"
        @interact-outside="keepForToasts"
        @escape-key-down="keepIfRequired"
      >
        <div class="flex items-start justify-between gap-4">
          <div class="flex min-w-0 flex-col gap-1">
            <DialogTitle class="m-0 text-title-sm font-semibold">{{ title }}</DialogTitle>
            <DialogDescription v-if="description" class="m-0 text-body-sm text-fg-muted">
              {{ description }}
            </DialogDescription>
          </div>
          <DialogClose
            v-if="!required"
            class="-mt-2 -mr-2 inline-flex size-hit shrink-0 items-center justify-center rounded-sm text-fg-muted hover:bg-surface-2"
            :aria-label="t('common.close')"
          >
            <X class="size-5" aria-hidden="true" />
          </DialogClose>
        </div>
        <div class="scroll-y -mr-(--scrollbar) min-h-0"><slot /></div>
        <!-- Stays in view while the content scrolls (warnings about the content). -->
        <div v-if="$slots.notice"><slot name="notice" /></div>
        <div v-if="$slots.footer" class="flex justify-end gap-2"><slot name="footer" /></div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
