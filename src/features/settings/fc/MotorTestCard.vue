<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { TriangleAlert } from '@lucide/vue'
import { AppButton } from '@/ui'
import SettingsCard from '../shared/SettingsCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { useParamValue } from '../shared/useParamValue'
import MotorDiagram from './MotorDiagram.vue'
import MotorSlider from './MotorSlider.vue'
import MotorMappingCard from './MotorMappingCard.vue'
import { motorLayout, outputsOfMotors, testLetter } from './motorLayout'
import { NEEDS_REBOOT, mappingProblem } from './motorMapping'
import { MAX_THROTTLE_PCT, THROTTLE_WARN_PCT, type MotorTarget } from './motorTest'
import { useMotorHold } from './useMotorHold'

/**
 * Motor test (`MAV_CMD_DO_MOTOR_TEST`, Copter, disarmed only; ADR 0010): a
 * slider per motor and one for all together. Locked until the pilot turns it
 * on and ticks that the propellers are off; both reset when the page closes,
 * the link drops, the vehicle changes or it arms. A motor spins while its
 * slider is up; raising another slider stops it.
 */
const { t } = useI18n()
const { vehicle, param, params } = useSetupVehicle()
const frameClass = useParamValue('FRAME_CLASS')
const frameType = useParamValue('FRAME_TYPE')

const enabled = ref(false)
const propsOff = ref(false)

/** The outputs carrying each Motor n, from `SERVOx_FUNCTION`. */
const motorOutputs = computed(() => outputsOfMotors(param))

const layout = computed(() => motorLayout(frameClass.current.value, frameType.current.value))

interface Slider extends MotorTarget {
  label: string
  name: string
}
/**
 * One slider per motor, named after its output function (Motor n). Without
 * a layout table only the test letters are known (one per motor output).
 */
const motors = computed<Slider[]>(() =>
  layout.value
    ? layout.value.map((m) => ({
        motor: m.testOrder,
        count: 1,
        label: t('fc.motors.test.motorShort', { n: m.motor }),
        name: t('fc.motors.test.motorName', { n: m.motor }),
      }))
    : Array.from({ length: motorOutputs.value.size }, (_, i) => ({
        motor: i + 1,
        count: 1,
        label: testLetter(i + 1),
        name: t('fc.motors.test.motorName', { n: testLetter(i + 1) }),
      })),
)
const all = computed<Slider>(() => ({
  motor: 1,
  count: motors.value.length,
  label: t('fc.motors.test.all'),
  name: t('fc.motors.test.allName'),
}))

// ---- state -------------------------------------------------------------------

const armed = computed(() => vehicle.value?.armed ?? false)
const lost = computed(() => !vehicle.value || vehicle.value.stale)
const { held, settling, ended, hold, stop, pressStop } = useMotorHold()

const isHeld = (s: MotorTarget) => held.value?.motor === s.motor && held.value.count === s.count
const valueOf = (s: MotorTarget) => (isHeld(s) ? held.value!.pct : 0)

const unlocked = computed(() => enabled.value && propsOff.value)
watch(unlocked, (is) => {
  if (!is) stop()
})
function lock() {
  stop()
  enabled.value = false
  propsOff.value = false
}
const linkLostDuringTest = ref(false)
watch([lost, () => vehicle.value?.system_id], ([isLost, id], [, before]) => {
  if (!isLost && id === before) return
  linkLostDuringTest.value = isLost && held.value !== null
  lock()
})
/** Armed by someone else: the vehicle also reports itself armed for the test. */
const armedByOther = computed(() => armed.value && !held.value && !settling.value)
watch(armedByOther, (is) => {
  if (is) lock()
})
watch(held, (h) => {
  if (h) linkLostDuringTest.value = false
})

/** Why the sliders are off, shown under them (never only on hover). */
const blocked = computed(() => {
  if (vehicle.value && vehicle.value.class !== 'copter') return t('fc.motors.test.copterOnly')
  if (lost.value) return t('fc.motors.test.linkLost')
  if (armedByOther.value) return t('fc.motors.test.armed')
  if (motors.value.length === 0) return t('fc.motors.test.noMotors')
  if (!unlocked.value) return t('fc.motors.test.locked')
  return null
})
const disabled = computed(() => blocked.value !== null || settling.value)

// The frame or an output function changed, or a slider is gone: the held
// motor may no longer be the one its slider names.
watch([() => JSON.stringify(motors.value), blocked], ([list, why], [before]) => {
  if (list !== before || why !== null) stop()
})
const heldName = computed(() => [all.value, ...motors.value].find(isHeld)?.name ?? null)

function onSlide(slider: Slider, pct: number) {
  const systemId = vehicle.value?.system_id
  if (systemId !== undefined && !disabled.value) hold(systemId, slider, pct)
}

/** The motors to mark in the picture (test order). */
const spinning = computed(() => {
  const h = held.value
  return h ? Array.from({ length: h.count }, (_, i) => h.motor + i) : []
})

// ---- guided mapping (ADR 0011) -------------------------------------------------

const mapping = ref(false)
/** Why this vehicle cannot be mapped, shown beside the button. */
const mappingBlocked = computed(() => {
  if (!layout.value) return t('fc.motors.map.noFrame')
  // The vehicle still does what these said before: a check now would mislead.
  const waiting = params.pendingReboot.filter((name) => NEEDS_REBOOT.includes(name))
  if (waiting.length > 0) return t('fc.motors.map.rebootFirst', { list: waiting.join(', ') })
  const problem = mappingProblem(layout.value, motorOutputs.value)
  switch (problem?.kind) {
    case undefined:
      return null
    case 'coaxial':
      return t('fc.motors.map.coaxial')
    case 'missing':
      return t('fc.motors.map.missing', { n: problem.motor })
    case 'doubled':
      return t('fc.motors.map.doubled', { n: problem.motor, list: problem.outputs.join(', ') })
  }
  return null
})
function spinForMapping(testOrder: number, pct: number) {
  const systemId = vehicle.value?.system_id
  if (systemId !== undefined && !disabled.value) hold(systemId, { motor: testOrder, count: 1 }, pct)
}

const status = computed(() => {
  if (held.value) {
    const h = held.value
    const slider = motors.value.find((m) => m.motor === h.motor)
    return h.count > 1
      ? t('fc.motors.test.spinningAll', { pct: h.pct })
      : t('fc.motors.test.spinning', { name: slider?.name ?? '', pct: h.pct })
  }
  if (linkLostDuringTest.value) return t('fc.motors.test.linkLostRunning')
  if (blocked.value) return blocked.value
  if (settling.value) return t('fc.motors.test.stopping')
  if (ended.value === 'left_front') return t('fc.motors.test.leftFront')
  return ended.value ? t('fc.motors.test.ended') : t('fc.motors.test.ready')
})
const statusTone = computed(() => {
  if (held.value) return 'font-medium text-accent'
  return linkLostDuringTest.value || blocked.value || (ended.value !== null && !settling.value)
    ? 'text-warn'
    : 'text-fg-muted'
})
const hard = computed(() => (held.value?.pct ?? 0) > THROTTLE_WARN_PCT)
</script>

<template>
  <SettingsCard
    :title="t('fc.motors.test.title')"
    :description="t('fc.motors.test.description')"
    data-testid="motor-test"
  >
    <div class="flex flex-col gap-1 rounded-md border border-line px-4 py-2">
      <div class="flex flex-wrap items-center gap-x-8">
        <label class="flex min-h-hit cursor-pointer items-center gap-3 text-body font-semibold">
          <input
            v-model="enabled"
            type="checkbox"
            class="size-5 shrink-0 cursor-pointer accent-[var(--accent)]"
            data-testid="motor-test-enable"
          />
          {{ t('fc.motors.test.enable') }}
        </label>
        <label class="flex min-h-hit cursor-pointer items-center gap-3 text-body font-semibold">
          <input
            v-model="propsOff"
            type="checkbox"
            class="size-5 shrink-0 cursor-pointer accent-[var(--accent)]"
            data-testid="motor-test-props"
          />
          {{ t('fc.motors.test.propsOff') }}
        </label>
      </div>
      <div class="flex items-start gap-3 pb-1 text-body-sm" role="note">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warn" aria-hidden="true" />
        <p class="m-0">
          <strong class="font-semibold text-warn">{{ t('fc.motors.test.warnTitle') }}</strong>
          {{ t('fc.motors.test.warn') }}
        </p>
      </div>
    </div>

    <MotorMappingCard
      v-if="mapping && layout"
      :layout="layout"
      :unlocked="blocked === null"
      :held="held !== null"
      :settling="settling"
      @spin="spinForMapping"
      @stop="pressStop"
      @close="mapping = false"
      @keydown.esc.stop.prevent="pressStop"
    />
    <div v-else class="@container">
      <div
        class="grid items-center gap-5"
        :class="layout ? '@2xl:grid-cols-[minmax(11rem,16rem)_minmax(0,46rem)]' : ''"
      >
        <div v-if="layout" class="mx-auto flex w-full max-w-[16rem] flex-col items-center gap-2">
          <div class="aspect-square w-full">
            <MotorDiagram :motors="layout" :spinning="spinning" data-testid="motor-diagram" />
          </div>
          <p class="m-0 text-center text-caption text-fg-muted">{{ t('fc.motors.test.legend') }}</p>
        </div>
        <p v-else class="m-0 text-body-sm text-fg-muted" data-testid="motor-no-diagram">
          {{ t('fc.motors.test.noDiagram') }}
        </p>

        <div class="flex min-w-0 flex-col gap-3">
          <div
            v-if="motors.length > 0"
            class="grid auto-cols-[minmax(var(--hit),1fr)] grid-flow-col overflow-x-auto rounded-md border border-line py-3"
            role="group"
            :aria-label="t('fc.motors.test.sliders')"
            data-testid="motor-sliders"
            @keydown.esc.stop.prevent="pressStop"
          >
            <MotorSlider
              v-if="motors.length > 1"
              class="border-r border-line"
              all
              :label="all.label"
              :name="all.name"
              :max="MAX_THROTTLE_PCT"
              :disabled="disabled"
              :held-name="heldName"
              :model-value="valueOf(all)"
              data-testid="motor-slider-all"
              @update:model-value="onSlide(all, $event)"
            />
            <MotorSlider
              v-for="m in motors"
              :key="m.motor"
              :label="m.label"
              :name="m.name"
              :max="MAX_THROTTLE_PCT"
              :disabled="disabled"
              :held-name="heldName"
              :model-value="valueOf(m)"
              :data-testid="`motor-slider-${m.label}`"
              @update:model-value="onSlide(m, $event)"
            />
          </div>

          <div class="flex items-center gap-3">
            <AppButton
              variant="danger"
              size="lg"
              class="w-32 shrink-0"
              :disabled="!held && !settling"
              data-testid="motor-test-stop"
              @click="pressStop"
            >
              {{ t('fc.motors.test.stop') }}
            </AppButton>
            <!-- Both lines always take their room, so nothing below moves. -->
            <div class="flex min-w-0 flex-col text-body-sm">
              <p
                class="m-0 min-h-[2lh] content-end @3xl:min-h-[1lh]"
                :class="statusTone"
                role="status"
                aria-live="polite"
                data-testid="motor-test-status"
              >
                {{ status }}
              </p>
              <p
                class="m-0 font-medium text-warn"
                :class="hard ? '' : 'invisible'"
                :role="hard ? 'alert' : undefined"
                :aria-hidden="!hard || undefined"
                data-testid="motor-test-throttle-warn"
              >
                {{ t('fc.motors.test.throttleWarn', { pct: THROTTLE_WARN_PCT }) }}
              </p>
            </div>
          </div>
        </div>
      </div>

      <div class="mt-5 flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-line pt-4">
        <p
          class="m-0 min-w-0 flex-1 text-body-sm"
          :class="mappingBlocked ? 'text-warn' : 'text-fg-muted'"
          data-testid="motor-mapping-hint"
        >
          {{ mappingBlocked ?? t('fc.motors.map.intro') }}
        </p>
        <AppButton
          :disabled="disabled || held !== null || mappingBlocked !== null"
          data-testid="motor-mapping-start"
          @click="mapping = true"
        >
          {{ t('fc.motors.map.start') }}
        </AppButton>
      </div>
    </div>
  </SettingsCard>
</template>
