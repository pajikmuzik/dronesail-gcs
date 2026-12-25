<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { testLetter, type MotorPosition } from './motorLayout'

/**
 * Top view of the frame for the motor test, front at the top: each motor with
 * its test letter, its output number and an arrow for the propeller's spin.
 * The motors spinning now are filled.
 */
const props = defineProps<{
  motors: MotorPosition[]
  spinning: number[]
  /**
   * Guided mapping: the places are buttons, without the expected letters and
   * arrows, which would suggest the answer. `taken` places carry the letter
   * of the motor found there.
   */
  picking?: { taken: ReadonlyMap<number, string>; selected: number | null; enabled: boolean }
}>()
const emit = defineEmits<{ pick: [motor: number] }>()
const { t } = useI18n()

/** Arms of the frame (two motors share an arm on coaxial frames). */
const arms = computed(() => new Set(props.motors.map((m) => `${m.x.toFixed(3)},${m.y.toFixed(3)}`)).size)
const coax = computed(() => props.motors.some((m) => m.pair !== null))
/** Rotor radius: as large as fits between neighbouring arms (and beside its pair). */
const r = computed(
  () => Math.min(0.36, 0.85 * Math.sin(Math.PI / Math.max(arms.value, 2))) * (coax.value ? 0.62 : 1),
)

const ARM_LENGTH = 1.05
const drawn = computed(() =>
  props.motors.map((m) => {
    // Coaxial pairs sit side by side across the arm.
    const shift = m.pair === null ? 0 : (m.pair === 0 ? -1 : 1) * r.value * 1.15
    const cx = m.x * ARM_LENGTH + m.y * shift
    const cy = -(m.y * ARM_LENGTH) + m.x * shift
    return { ...m, cx, cy, letter: testLetter(m.testOrder), arrow: arrow(cx, cy, m.spin) }
  }),
)

/** A short arc over the rotor with its head in the direction of spin (screen = top view). */
function arrow(cx: number, cy: number, spin: 'cw' | 'ccw') {
  const radius = r.value * 1.32
  const from = spin === 'cw' ? -55 : 55
  const to = -from
  const point = (deg: number) => {
    const a = ((deg - 90) * Math.PI) / 180
    return [cx + radius * Math.cos(a), cy + radius * Math.sin(a)] as const
  }
  const [x1, y1] = point(from)
  const [x2, y2] = point(to)
  const sweep = spin === 'cw' ? 1 : 0
  // Arrow head: along the tangent at the end, pointing on round the circle.
  const a = ((to - 90) * Math.PI) / 180
  const dir = spin === 'cw' ? 1 : -1
  const tx = -Math.sin(a) * dir
  const ty = Math.cos(a) * dir
  const h = r.value * 0.42
  const nx = -ty
  const ny = tx
  const head = [
    [x2 + tx * h, y2 + ty * h],
    [x2 + nx * h * 0.55, y2 + ny * h * 0.55],
    [x2 - nx * h * 0.55, y2 - ny * h * 0.55],
  ]
  return {
    path: `M ${x1} ${y1} A ${radius} ${radius} 0 0 ${sweep} ${x2} ${y2}`,
    head: head.map((p) => p.join(',')).join(' '),
  }
}

const canPick = (motor: number) => !!props.picking?.enabled && !props.picking.taken.has(motor)
const pick = (motor: number) => {
  if (canPick(motor)) emit('pick', motor)
}
const isFilled = (m: { motor: number; testOrder: number }) =>
  props.picking ? props.picking.selected === m.motor : props.spinning.includes(m.testOrder)
const text = (m: { motor: number; letter: string }) =>
  props.picking ? (props.picking.taken.get(m.motor) ?? '?') : m.letter

/** Where a place is, for screen readers: the picture itself says it to the eye. */
function where(m: MotorPosition) {
  const near = 0.2
  const end = m.y > near ? 'front' : m.y < -near ? 'back' : null
  const side = m.x > near ? 'right' : m.x < -near ? 'left' : null
  return [end, side].flatMap((k) => (k ? [t(`fc.motors.map.at.${k}`)] : [])).join(' ')
}
const label = (m: MotorPosition & { letter: string }) =>
  props.picking
    ? t('fc.motors.map.place', { where: where(m), n: m.motor })
    : t('fc.motors.test.motorLabel', {
        letter: m.letter,
        n: m.motor,
        spin: t(`fc.motors.test.spin.${m.spin}`),
      })
</script>

<template>
  <!-- A group, not an image, so each motor's own label stays readable. -->
  <svg viewBox="-1.75 -1.75 3.5 3.5" class="size-full" role="group" :aria-label="t('fc.motors.test.diagram')">
    <path d="M -0.14 -1.5 L 0 -1.68 L 0.14 -1.5 Z" class="fill-fg-muted" />
    <line
      v-for="m in drawn"
      :key="`arm-${m.motor}`"
      x1="0"
      y1="0"
      :x2="m.x * ARM_LENGTH"
      :y2="-m.y * ARM_LENGTH"
      class="stroke-line-strong"
      stroke-width="0.1"
      stroke-linecap="round"
    />
    <circle r="0.18" class="fill-line-strong" />
    <g
      v-for="m in drawn"
      :key="m.motor"
      :data-motor="m.motor"
      :aria-label="label(m)"
      :role="picking ? 'button' : 'img'"
      :tabindex="picking ? (canPick(m.motor) ? 0 : -1) : undefined"
      :aria-disabled="picking && !canPick(m.motor) ? true : undefined"
      :aria-pressed="picking ? picking.selected === m.motor : undefined"
      :class="
        picking
          ? canPick(m.motor)
            ? 'cursor-pointer outline-offset-2 focus-visible:outline-2 focus-visible:outline-accent'
            : 'cursor-not-allowed opacity-50'
          : ''
      "
      @click="pick(m.motor)"
      @keydown.enter.prevent="pick(m.motor)"
      @keydown.space.prevent="pick(m.motor)"
    >
      <circle
        :cx="m.cx"
        :cy="m.cy"
        :r="r"
        stroke-width="0.05"
        :class="isFilled(m) ? 'fill-accent stroke-accent' : 'fill-surface stroke-fg-muted'"
      />
      <path
        v-if="!picking"
        :d="m.arrow.path"
        fill="none"
        class="stroke-fg-muted"
        stroke-width="0.045"
        stroke-linecap="round"
      />
      <polygon v-if="!picking" :points="m.arrow.head" class="fill-fg-muted" />
      <text
        :x="m.cx"
        :y="m.cy"
        text-anchor="middle"
        dominant-baseline="central"
        :font-size="r * 0.95"
        font-weight="700"
        :class="isFilled(m) ? 'fill-on-accent' : 'fill-fg'"
      >
        {{ text(m) }}
      </text>
      <text
        :x="m.cx"
        :y="m.cy + r + r * 0.62"
        text-anchor="middle"
        dominant-baseline="central"
        :font-size="Math.max(0.15, r * 0.48)"
        class="fill-fg-muted"
      >
        {{ t('fc.motors.test.motorShort', { n: m.motor }) }}
      </text>
    </g>
  </svg>
</template>
