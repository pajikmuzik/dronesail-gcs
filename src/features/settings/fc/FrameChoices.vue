<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import FrameDiagram from './FrameDiagram.vue'

/**
 * A grid of frame cards, one per option: a picture and the option's name.
 * The vehicle's value is marked "Current"; picking another makes a draft
 * (marked "New") that the parameter row below writes. One card is checked:
 * the draft, else the vehicle's value. Keyboard as a radio group: one tab
 * stop, and the arrow keys (Home, End) pick the next card.
 */
const props = defineProps<{
  /** Which parameter the cards set, for their test ids. */
  group: 'class' | 'type'
  label: string
  options: readonly { value: number; label: string }[]
  current: number | null
  shown: number | null
  /** The class and type to draw for an option. */
  picture: (value: number) => { frameClass: number; frameType: number | null }
  disabled?: boolean
}>()
const emit = defineEmits<{ pick: [value: number] }>()
const { t } = useI18n()

/** Lets a name without spaces wrap between its words: "BetaFlightX", "Reversed". */
const ZERO_WIDTH_SPACE = '\u200b'
const wrappable = (name: string) => name.replace(/(\S)(?=[A-Z][a-z])/g, `$1${ZERO_WIDTH_SPACE}`)

const pending = (value: number) => value === props.shown && props.shown !== props.current
const mark = (value: number) =>
  pending(value)
    ? t('fc.frame.new')
    : value === props.current && props.shown !== props.current
      ? t('fc.frame.current')
      : ''

/** The one card in the tab order: the checked one, else the first. */
const tabStop = computed(() =>
  props.options.some((o) => o.value === props.shown) ? props.shown : (props.options[0]?.value ?? null),
)
const cards = ref<HTMLButtonElement[]>([])
const id = useId()

const STEP: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }
function onKey(event: KeyboardEvent, index: number) {
  const n = props.options.length
  const next =
    event.key === 'Home'
      ? 0
      : event.key === 'End'
        ? n - 1
        : STEP[event.key] !== undefined
          ? (index + STEP[event.key]! + n) % n
          : null
  const option = next === null ? undefined : props.options[next]
  if (next === null || !option) return
  event.preventDefault()
  emit('pick', option.value)
  cards.value[next]?.focus()
}
</script>

<template>
  <div
    role="radiogroup"
    :aria-label="label"
    class="grid grid-cols-[repeat(auto-fill,minmax(7.5rem,1fr))] gap-3"
  >
    <button
      v-for="(o, i) in options"
      :key="o.value"
      ref="cards"
      type="button"
      role="radio"
      :aria-checked="o.value === shown"
      :aria-label="o.label"
      :aria-describedby="mark(o.value) ? `${id}-${o.value}` : undefined"
      :tabindex="o.value === tabStop ? 0 : -1"
      :disabled="disabled"
      class="relative flex flex-col items-center gap-2 rounded-md border-2 px-2 pt-4 pb-3 text-body-sm hover:bg-surface-2 disabled:opacity-60"
      :class="
        o.value !== shown
          ? 'border-transparent text-fg-muted shadow-[inset_0_0_0_1px_var(--line)]'
          : pending(o.value)
            ? 'border-dashed border-accent bg-accent-soft/40 text-accent'
            : 'border-accent bg-accent-soft text-accent'
      "
      :data-testid="`frame-${group}-${o.value}`"
      @click="emit('pick', o.value)"
      @keydown="onKey($event, i)"
    >
      <span class="size-16"><FrameDiagram v-bind="picture(o.value)" /></span>
      <span
        class="w-full text-center leading-snug font-medium [overflow-wrap:anywhere]"
        :class="o.value === shown ? '' : 'text-fg'"
        >{{ wrappable(o.label) }}</span
      >
      <!-- Fixed slot, so cards keep their height when the marks move. -->
      <span :id="`${id}-${o.value}`" class="mt-auto h-4 text-caption leading-4">{{ mark(o.value) }}</span>
    </button>
  </div>
</template>
