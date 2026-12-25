<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRight, CircleCheck, RotateCcw, RotateCw, TriangleAlert } from '@lucide/vue'
import { AppButton, SliderField, useToastStore } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import MotorDiagram from './MotorDiagram.vue'
import { outputsOfMotors, testLetter, type MotorPosition, type Spin } from './motorLayout'
import {
  APPLY_WAIT_MS,
  MAPPING_PARAMS,
  DEFAULT_PROBE_PCT,
  MAX_PROBE_PCT,
  MIN_PROBE_PCT,
  PROBE_MS,
  mappingProblem,
  probesOf,
  propose,
  reversal,
  type Answer,
  type Probe,
} from './motorMapping'
import { writeAll } from './rcCalibration'

/**
 * Guided motor mapping (ADR 0011), inside the motor test card: spin one
 * motor per press, ask where it spun and which way, then show every change
 * and write it only when the pilot says so. The card owns the unlock and the
 * held test; losing the unlock closes this with nothing written.
 */
const props = defineProps<{
  layout: MotorPosition[]
  /** Enabled, propellers off, disarmed and connected. */
  unlocked: boolean
  /** A motor is spinning. */
  held: boolean
  /** Stopped, but the vehicle may still report the test's arm. */
  settling: boolean
}>()
const emit = defineEmits<{ spin: [testOrder: number, pct: number]; stop: []; close: [] }>()
const { t } = useI18n()
const toasts = useToastStore()
const params = useParamsStore()
const lockKey = Symbol('motor mapping')
const metaStore = useParamMetaStore()
const { vehicle, param } = useSetupVehicle()

const armed = computed(() => vehicle.value?.armed ?? false)
const frame = computed(() =>
  ['FRAME_CLASS', 'FRAME_TYPE']
    .map((name) => metaStore.of(name)?.options.find((o) => o.value === param(name))?.label ?? param(name))
    .join(', '),
)

// ---- asking --------------------------------------------------------------------

const phase = ref<'ask' | 'review' | 'written'>('ask')
const probes = ref<Probe[]>([])
const answers = ref<Answer[]>([])
/** The present motor has spun, so there is something to answer. */
const spun = ref(false)
const place = ref<number | null>(null)
const pct = ref(DEFAULT_PROBE_PCT)
const probe = computed(() => probes.value[answers.value.length] ?? null)
const canSpin = computed(() => props.unlocked && !props.held && !props.settling && probe.value !== null)
const canAnswer = computed(() => props.held || spun.value)
/** Places already given to a motor, with its test letter. */
const taken = computed(
  () =>
    new Map(
      answers.value.flatMap((a, i) =>
        a === 'nothing' ? [] : [[a.place, testLetter(probes.value[i]!.testOrder)] as const],
      ),
    ),
)

const vehicleMapping = () => outputsOfMotors(param)
const root = ref<HTMLElement | null>(null)
/** Reads the new step to screen readers and keeps the keyboard in the card. */
async function focusStep() {
  await nextTick()
  root.value?.querySelector<HTMLElement>('[data-step]')?.focus({ preventScroll: true })
}

/** The vehicle and the parameter values the answers and the review are for. */
let systemId: number | null = null
const basis = ref(new Map<string, number | null>())
/** This card's own writes, which may change those values. */
const ours = ref(new Map<string, number>())
const sameVehicle = () => systemId !== null && vehicle.value?.system_id === systemId

function begin() {
  const outputs = vehicleMapping()
  if (!vehicle.value || mappingProblem(props.layout, outputs)) return emit('close')
  systemId = vehicle.value.system_id
  basis.value = new Map(MAPPING_PARAMS.map((name) => [name, param(name)]))
  ours.value = new Map()
  probes.value = probesOf(props.layout, outputs)
  answers.value = []
  spun.value = false
  place.value = null
  failed.value = false
  phase.value = 'ask'
  void focusStep()
}

let timer: ReturnType<typeof setTimeout> | undefined
function halt() {
  clearTimeout(timer)
  // While settling the motor may still run: the stop goes out again (ADR 0024).
  if (props.held || props.settling) emit('stop')
}
function spin() {
  if (!canSpin.value || !probe.value) return
  emit('spin', probe.value.testOrder, pct.value)
  timer = setTimeout(() => {
    spun.value = true
    halt()
  }, PROBE_MS)
}
// Refused, or ended by the vehicle or the Stop button.
watch(
  () => props.held,
  (is) => {
    if (!is) clearTimeout(timer)
  },
)

function pick(motor: number) {
  if (!canAnswer.value || taken.value.has(motor)) return
  spun.value = true
  place.value = motor
}
function answer(a: Answer) {
  if (!canAnswer.value) return
  halt()
  answers.value = [...answers.value, a]
  place.value = null
  spun.value = false
  if (answers.value.length === probes.value.length) toReview()
  void focusStep()
}
const turned = (spin: Spin) => {
  if (place.value !== null) answer({ place: place.value, spin })
}
function back() {
  halt()
  if (place.value === null) answers.value = answers.value.slice(0, -1)
  place.value = null
  spun.value = false
  phase.value = 'ask'
  void focusStep()
}

// ---- review and write ----------------------------------------------------------

const mapping = computed(() => propose(props.layout, probes.value, answers.value))
const silent = computed(() => mapping.value.rows.filter((r) => r.to === null).map((r) => r.output))
const wrongWay = computed(() => mapping.value.rows.filter((r) => r.wrongWay).map((r) => r.output))
/** Fixed when the review opens: worked out again after its own write, it would undo it. */
const reverse = ref<{ name: string; value: number } | null>(null)
const reverseToo = ref(true)
const isOpen = (w: { name: string; value: number }) => param(w.name) !== w.value
const writes = computed(() => [
  ...mapping.value.writes.filter(isOpen),
  ...(reverse.value && reverseToo.value ? [reverse.value].filter(isOpen) : []),
])
const allGood = computed(
  () => mapping.value.writes.length === 0 && wrongWay.value.length === 0 && silent.value.length === 0,
)
const progress = ref<number | null>(null)
const total = ref(0)
/** A write failed: the mapping may be half written. */
const failed = ref(false)
const reversed = ref(false)

function toReview() {
  reverse.value = reversal(wrongWay.value, param)
  reverseToo.value = true
  phase.value = 'review'
}

let unmounted = false
async function write() {
  const list = writes.value
  const target = systemId
  if (target === null || !sameVehicle() || list.length === 0 || !canWrite.value) return
  total.value = list.length
  progress.value = 0
  const result = await writeAll(
    list,
    // Checked before every write: arming or losing the vehicle stops the rest.
    (name, value) => {
      if (armed.value || !vehicle.value || vehicle.value.stale || !sameVehicle() || outdated.value)
        return Promise.resolve({ kind: 'cancelled' } as const)
      ours.value.set(name, value)
      return params.write(name, value, { quiet: true, systemId: target })
    },
    (done) => (progress.value = done),
  )
  if (result.failed) {
    failed.value = true
    toasts.push({
      tone: 'bad',
      title: t('fc.motors.map.partial', { done: result.done, total: list.length }),
      description: t('fc.motors.map.partialHint'),
    })
  } else {
    await applied()
    toasts.push({ tone: 'ok', title: t('fc.motors.map.done', { count: list.length }) })
  }
  progress.value = null
  if (unmounted) params.setWriteLock(lockKey, false)
  else if (!props.unlocked || !sameVehicle() || outdated.value) emit('close')
  else void focusStep()
}
/** Everything is written; until the vehicle uses it, no motor may spin. */
async function applied() {
  failed.value = false
  reversed.value = !!reverse.value && ours.value.has(reverse.value.name)
  await new Promise((resolve) => setTimeout(resolve, APPLY_WAIT_MS))
  phase.value = 'written'
}
// A write whose answer was lost can still have reached the vehicle.
watch(
  () => failed.value && progress.value === null && writes.value.length === 0,
  async (all) => {
    if (!all) return
    progress.value = total.value
    await applied()
    progress.value = null
    if (unmounted) params.setWriteLock(lockKey, false)
  },
)
const canWrite = computed(
  () => props.unlocked && !armed.value && !props.settling && !props.held && progress.value === null,
)

// ---- lifetime ------------------------------------------------------------------

watch(
  () => props.unlocked,
  (is) => {
    // A write in progress stops itself and reports first.
    if (!is && progress.value === null) emit('close')
  },
)
/** Someone else changed a value the answers and the review are built on. */
const outdated = computed(() =>
  MAPPING_PARAMS.some((name) => {
    const now = param(name)
    return now !== (basis.value.get(name) ?? null) && now !== ours.value.get(name)
  }),
)
watch([() => vehicle.value?.system_id, outdated], () => {
  if (progress.value !== null || (sameVehicle() && !outdated.value)) return
  if (sameVehicle()) toasts.push({ tone: 'warn', title: t('fc.motors.map.outdated') })
  emit('close')
})
// Fields stay read-only, so nothing changes under the review.
onMounted(() => {
  params.setWriteLock(lockKey, true)
  begin()
})
onBeforeUnmount(() => {
  unmounted = true
  halt()
  // A write in progress keeps the fields locked until it has ended.
  if (progress.value === null) params.setWriteLock(lockKey, false)
})

const step = computed(() => {
  if (props.held && place.value === null) return t('fc.motors.map.where')
  if (place.value !== null) return t('fc.motors.map.which')
  return spun.value ? t('fc.motors.map.where') : t('fc.motors.map.press')
})
</script>

<template>
  <section ref="root" class="@container flex flex-col gap-4" data-testid="motor-mapping">
    <div
      v-if="phase === 'ask' && probe"
      class="grid items-center gap-5 @2xl:grid-cols-[minmax(16rem,20rem)_minmax(0,34rem)]"
    >
      <div class="mx-auto aspect-square w-full max-w-[20rem]">
        <MotorDiagram
          :motors="layout"
          :spinning="[]"
          :picking="{ taken, selected: place, enabled: canAnswer }"
          @pick="pick"
        />
      </div>

      <!-- Every control is always there, so nothing moves between the steps. -->
      <div class="flex min-w-0 flex-col gap-3">
        <div class="flex flex-col gap-0.5">
          <p
            class="m-0 text-body-sm font-medium text-fg-muted tabular-nums"
            data-testid="motor-mapping-count"
          >
            {{ t('fc.motors.map.step', { n: answers.length + 1, total: probes.length, frame }) }}
          </p>
          <p
            class="m-0 min-h-[2lh] text-body font-semibold outline-none"
            tabindex="-1"
            data-step
            role="status"
            data-testid="motor-mapping-step"
          >
            {{ step }}
          </p>
        </div>

        <div class="flex gap-2">
          <AppButton
            variant="primary"
            size="lg"
            class="min-w-0 flex-1"
            :disabled="!canSpin"
            data-testid="motor-mapping-spin"
            @click="spin"
          >
            {{
              held
                ? t('fc.motors.map.spinning')
                : settling
                  ? t('fc.motors.test.stopping')
                  : spun
                    ? t('fc.motors.map.again')
                    : t('fc.motors.map.spin')
            }}
          </AppButton>
          <AppButton
            variant="danger"
            size="lg"
            class="w-28 shrink-0"
            :disabled="!held && !settling"
            data-testid="motor-mapping-stop"
            @click="emit('stop')"
          >
            {{ t('fc.motors.test.stop') }}
          </AppButton>
        </div>

        <div class="grid grid-cols-2 gap-2">
          <AppButton
            size="lg"
            :disabled="place === null"
            data-testid="motor-mapping-ccw"
            @click="turned('ccw')"
          >
            <template #icon><RotateCcw class="size-5 shrink-0" aria-hidden="true" /></template>
            {{ t('fc.motors.map.ccw') }}
          </AppButton>
          <AppButton
            size="lg"
            :disabled="place === null"
            data-testid="motor-mapping-cw"
            @click="turned('cw')"
          >
            <template #icon><RotateCw class="size-5 shrink-0" aria-hidden="true" /></template>
            {{ t('fc.motors.map.cw') }}
          </AppButton>
          <AppButton :disabled="!canAnswer" data-testid="motor-mapping-nothing" @click="answer('nothing')">
            {{ t('fc.motors.map.nothing') }}
          </AppButton>
          <AppButton
            :disabled="answers.length === 0 && place === null"
            data-testid="motor-mapping-back"
            @click="back"
          >
            {{ t('fc.motors.map.back') }}
          </AppButton>
        </div>

        <SliderField
          v-model="pct"
          :label="t('fc.motors.map.throttle')"
          :min="MIN_PROBE_PCT"
          :max="MAX_PROBE_PCT"
          unit="%"
          data-testid="motor-mapping-throttle"
        />
        <AppButton variant="ghost" data-testid="motor-mapping-close" @click="emit('close')">
          {{ t('fc.motors.map.leave') }}
        </AppButton>
      </div>
    </div>

    <!-- Review: every change, nothing written yet. -->
    <div v-else-if="phase === 'review'" class="flex flex-col gap-3" data-testid="motor-mapping-review">
      <p
        class="m-0 flex items-start gap-2 text-body outline-none"
        :class="allGood ? 'font-semibold text-ok' : ''"
        tabindex="-1"
        data-step
        role="status"
        data-testid="motor-mapping-verdict"
      >
        <CircleCheck v-if="allGood" class="mt-0.5 size-5 shrink-0" aria-hidden="true" />
        {{
          allGood
            ? t('fc.motors.map.good')
            : writes.length > 0
              ? t('fc.motors.map.review')
              : t('fc.motors.map.nothingToWrite')
        }}
      </p>
      <table class="w-full border-collapse text-body-sm">
        <thead>
          <tr class="text-left text-caption text-fg-muted">
            <th class="py-1 font-medium">{{ t('fc.motors.map.output') }}</th>
            <th class="py-1 font-medium">{{ t('fc.motors.map.motor') }}</th>
            <th class="py-1 font-medium">{{ t('fc.motors.map.direction') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="r in mapping.rows"
            :key="r.output"
            class="border-t border-line"
            :data-testid="`motor-mapping-row-${r.output}`"
          >
            <td class="py-2">{{ t('fc.motors.outputs.output', { n: r.output }) }}</td>
            <td class="py-2">
              <span v-if="r.to === null" class="font-medium text-warn">{{
                t('fc.motors.map.silent', { n: r.from })
              }}</span>
              <span v-else-if="r.to === r.from">{{ t('fc.motors.test.motorName', { n: r.from }) }}</span>
              <span v-else class="inline-flex items-center gap-1">
                <span class="text-fg-muted">{{ t('fc.motors.test.motorName', { n: r.from }) }}</span>
                <ArrowRight class="size-3 text-fg-subtle" :aria-label="t('fc.motors.map.becomes')" />
                <span class="font-semibold text-accent">{{
                  t('fc.motors.test.motorName', { n: r.to })
                }}</span>
              </span>
            </td>
            <td class="py-2" :class="r.wrongWay ? 'font-medium text-warn' : 'text-fg-muted'">
              {{
                r.to === null ? '—' : r.wrongWay ? t('fc.motors.map.wrongWay') : t('fc.motors.map.rightWay')
              }}
            </td>
          </tr>
        </tbody>
      </table>

      <p
        v-if="failed"
        class="m-0 flex items-start gap-2 rounded-md bg-bad-soft px-3 py-2 text-body-sm font-medium text-bad"
        role="alert"
        data-testid="motor-mapping-failed"
      >
        <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        {{ t('fc.motors.map.failed') }}
      </p>
      <p
        v-if="mapping.stuck.length > 0"
        class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm"
        data-testid="motor-mapping-stuck"
      >
        {{ t('fc.motors.map.stuck', { list: mapping.stuck.join(', ') }) }}
      </p>
      <p v-else-if="silent.length > 0" class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm">
        {{ t('fc.motors.map.checkSilent') }}
      </p>
      <label v-if="reverse" class="flex min-h-hit cursor-pointer items-center gap-3 text-body-sm font-medium">
        <input
          v-model="reverseToo"
          type="checkbox"
          class="size-5 shrink-0 cursor-pointer accent-[var(--accent)]"
          :disabled="progress !== null"
          data-testid="motor-mapping-reverse"
        />
        {{ t('fc.motors.map.reverse', { list: wrongWay.join(', '), name: reverse.name }) }}
      </label>
      <p
        v-if="wrongWay.length > 0 && !(reverse && reverseToo)"
        class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm"
        data-testid="motor-mapping-wires"
      >
        {{ t('fc.motors.map.wires', { list: wrongWay.join(', ') }) }}
      </p>

      <div class="flex flex-wrap items-center justify-end gap-2">
        <span v-if="progress !== null" class="mr-auto text-caption text-fg-muted" role="status">
          {{ t('fc.motors.map.writing', { done: progress, total }) }}
        </span>
        <AppButton
          v-if="!failed && !allGood"
          :disabled="progress !== null"
          data-testid="motor-mapping-back"
          @click="back"
        >
          {{ t('fc.motors.map.back') }}
        </AppButton>
        <AppButton
          :variant="writes.length > 0 ? 'secondary' : 'primary'"
          :disabled="progress !== null"
          data-testid="motor-mapping-close"
          @click="emit('close')"
        >
          {{ writes.length > 0 ? t('fc.motors.map.discard') : t('fc.motors.map.finish') }}
        </AppButton>
        <AppButton
          v-if="writes.length > 0 || progress !== null"
          variant="primary"
          :disabled="!canWrite"
          :loading="progress !== null"
          data-testid="motor-mapping-write"
          @click="write"
        >
          {{ t('fc.motors.map.write', { count: writes.length }) }}
        </AppButton>
      </div>
    </div>

    <div v-else-if="phase === 'written'" class="flex flex-col gap-3" data-testid="motor-mapping-written">
      <p class="m-0 text-body outline-none" tabindex="-1" data-step role="status">
        {{ reversed ? t('fc.motors.map.writtenReboot') : t('fc.motors.map.written') }}
      </p>
      <div class="flex justify-end gap-2">
        <AppButton data-testid="motor-mapping-close" @click="emit('close')">
          {{ t('fc.motors.map.finish') }}
        </AppButton>
        <AppButton v-if="!reversed" variant="primary" data-testid="motor-mapping-check" @click="begin">
          {{ t('fc.motors.map.check') }}
        </AppButton>
      </div>
    </div>
  </section>
</template>
