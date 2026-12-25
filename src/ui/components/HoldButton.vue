<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHoldToConfirm } from '../composables/useHoldToConfirm'

/**
 * A button that must be held down for `holdMs` before it fires `confirm`.
 *
 * Only the main mouse button, a finger or Space/Enter holds it. Letting go or
 * sliding off it cancels. It opens no context menu: a long press with a finger
 * asks for one, and the menu can swallow the release. If it is disabled during a hold,
 * the hold goes on, and the element is disabled only after it: a disabled
 * element may not hear the release, and a radio that drops out for a moment
 * must not cancel an emergency stop.
 */
const props = withDefaults(
  defineProps<{ label: string; holdMs?: number; tone?: 'danger' | 'primary'; disabled?: boolean }>(),
  { holdMs: 1500, tone: 'danger', disabled: false },
)
const emit = defineEmits<{ confirm: [] }>()
const { t } = useI18n()

const hold = useHoldToConfirm(
  () => props.holdMs,
  () => emit('confirm'),
)
const { progress, holding, stop, onKeyup } = hold

const button = ref<HTMLButtonElement | null>(null)
/** The pointer that holds the button. Followed on the window, wherever it goes. */
let pointerId: number | null = null

function start(event: PointerEvent) {
  if (props.disabled || holding.value || event.button !== 0) return
  pointerId = event.pointerId
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerEnd)
  window.addEventListener('pointercancel', onPointerEnd)
  hold.start()
}

function cancel() {
  pointerId = null
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerEnd)
  window.removeEventListener('pointercancel', onPointerEnd)
  stop()
}

/**
 * A finger stays captured by the element it pressed, so sliding off sends no
 * `pointerleave` until it lifts. The position tells.
 */
function onPointerMove(event: PointerEvent) {
  const box = button.value?.getBoundingClientRect()
  if (event.pointerId !== pointerId || !box) return
  const { clientX: x, clientY: y } = event
  if (x < box.left || x > box.right || y < box.top || y > box.bottom) cancel()
}

function onPointerEnd(event: PointerEvent) {
  if (event.pointerId === pointerId) cancel()
}

onBeforeUnmount(cancel)

function onKeydown(event: KeyboardEvent) {
  if (!props.disabled) hold.onKeydown(event)
}
</script>

<template>
  <button
    ref="button"
    type="button"
    class="relative isolate inline-flex min-h-hit items-center justify-center gap-2 overflow-hidden rounded-sm px-4 text-body-sm font-semibold select-none touch-none disabled:cursor-not-allowed disabled:opacity-50"
    :class="tone === 'danger' ? 'bg-bad-soft text-bad' : 'bg-accent-soft text-accent'"
    :aria-label="t('hold.ariaLabel', { action: label })"
    :disabled="disabled && !holding"
    :data-holding="holding || undefined"
    @pointerdown.prevent="start"
    @pointerup="cancel"
    @pointerleave="cancel"
    @pointercancel="cancel"
    @contextmenu.prevent
    @keydown="onKeydown"
    @keyup="onKeyup"
    @blur="cancel"
  >
    <span
      class="absolute inset-y-0 left-0 -z-10"
      :class="tone === 'danger' ? 'bg-bad' : 'bg-accent'"
      :style="{ width: `${progress * 100}%`, opacity: 0.28 }"
      aria-hidden="true"
    />
    <slot name="icon" />
    <span>{{ holding ? t('hold.holding') : label }}</span>
  </button>
</template>
