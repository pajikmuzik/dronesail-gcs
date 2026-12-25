<script setup lang="ts">
import { ref, watch } from 'vue'

/**
 * One vertical motor slider: percent above, name below. It moves only by
 * dragging its thumb (the drag is relative, so grabbing the thumb off-centre
 * changes nothing) or by keys. A tap on the track does nothing and End is
 * off: neither may jump a motor to a high throttle.
 */
const props = defineProps<{
  label: string
  /** Full name for assistive tech. */
  name: string
  max: number
  disabled: boolean
  /** Name of the slider that is up, if any. */
  heldName: string | null
  /** The ALL slider is set apart in amber. */
  all?: boolean
}>()
const model = defineModel<number>({ required: true })

const PAGE_STEP = 10
const track = ref<HTMLElement | null>(null)
let drag: { pointerId: number; y: number; from: number } | null = null
/** A key still down since before the slider was reset: its repeats do nothing. */
let staleKey = false
let emitted = model.value

function set(value: number) {
  const next = Math.min(props.max, Math.max(0, Math.round(value)))
  emitted = next
  if (next !== model.value) model.value = next
}

function onDown(event: PointerEvent) {
  if (props.disabled || event.button !== 0) return
  const thumb = event.currentTarget as HTMLElement
  thumb.setPointerCapture?.(event.pointerId)
  drag = { pointerId: event.pointerId, y: event.clientY, from: model.value }
}
function onMove(event: PointerEvent) {
  const height = track.value?.clientHeight ?? 0
  if (!drag || drag.pointerId !== event.pointerId || height === 0) return
  set(drag.from + ((drag.y - event.clientY) / height) * props.max)
}
function onUp(event: PointerEvent) {
  if (drag?.pointerId === event.pointerId) drag = null
}
// The test ended or moved to another motor: a finger still on the thumb or a
// key still down must not start it again.
watch(
  () => [model.value, props.disabled, props.heldName] as const,
  ([value, disabled, heldName]) => {
    const taken = heldName !== null && heldName !== props.name
    if (disabled || taken || value !== emitted) {
      drag = null
      staleKey = true
    }
    emitted = value
  },
)

const KEYS: Record<string, (value: number) => number> = {
  ArrowUp: (v) => v + 1,
  ArrowRight: (v) => v + 1,
  ArrowDown: (v) => v - 1,
  ArrowLeft: (v) => v - 1,
  PageUp: (v) => v + PAGE_STEP,
  PageDown: (v) => v - PAGE_STEP,
  Home: () => 0,
}
function onKey(event: KeyboardEvent) {
  const step = KEYS[event.key]
  if (!step) return
  event.preventDefault()
  if (!event.repeat) staleKey = false
  if (!props.disabled && !staleKey) set(step(model.value))
}
</script>

<template>
  <div class="flex min-w-hit flex-col items-center gap-2" :class="disabled ? 'opacity-45' : ''">
    <span
      class="tabular w-full text-center text-body-sm font-semibold"
      :class="all ? 'text-warn' : 'text-accent'"
      data-testid="motor-slider-value"
      >{{ model }}%</span
    >
    <!-- Room for the thumb at both ends. -->
    <div class="py-3">
      <div ref="track" class="relative h-44 w-2 rounded-pill bg-surface-3">
        <div
          class="absolute inset-x-0 bottom-0 rounded-pill"
          :class="all ? 'bg-warn' : 'bg-accent'"
          :style="{ height: `${(model / max) * 100}%` }"
        />
        <div
          role="slider"
          :tabindex="disabled ? -1 : 0"
          :aria-label="name"
          aria-orientation="vertical"
          :aria-valuemin="0"
          :aria-valuemax="max"
          :aria-valuenow="model"
          :aria-valuetext="`${model} %`"
          :aria-disabled="disabled || undefined"
          class="absolute left-1/2 grid size-hit -translate-x-1/2 translate-y-1/2 touch-none place-items-center rounded-full select-none"
          :class="disabled ? 'cursor-not-allowed' : 'cursor-grab active:cursor-grabbing'"
          :style="{ bottom: `${(model / max) * 100}%` }"
          @pointerdown="onDown"
          @pointermove="onMove"
          @pointerup="onUp"
          @pointercancel="onUp"
          @lostpointercapture="onUp"
          @keydown="onKey"
        >
          <span
            class="size-6 rounded-full shadow-md ring-2 ring-surface"
            :class="disabled ? 'bg-fg-subtle' : all ? 'bg-warn' : 'bg-accent'"
            aria-hidden="true"
          />
        </div>
      </div>
    </div>
    <span
      class="text-body-sm font-semibold"
      :class="all ? 'text-warn' : 'text-fg-muted'"
      aria-hidden="true"
      >{{ label }}</span
    >
  </div>
</template>
