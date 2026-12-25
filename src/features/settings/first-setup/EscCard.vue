<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl, SelectField } from '@/ui'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { useParamValue } from '../shared/useParamValue'
import ReviewAndWrite from './ReviewAndWrite.vue'
import { DSHOT_TYPES, PWM_TYPES, PwmType, escKind, escValues, ioDshotProblem } from './esc'

/**
 * Step 5, ESCs: what kind they are, then the settings that kind needs. The
 * app never starts an ESC calibration; it describes ArduPilot's steps, for
 * PWM and OneShot only (ADR 0029).
 */
const { t } = useI18n()
const { param, vehicle } = useSetupVehicle()
const pwmType = useParamValue('MOT_PWM_TYPE')

const KINDS = ['dshot', 'pwm', 'can'] as const
type Kind = (typeof KINDS)[number]
const own = computed<Kind>(() => {
  const kind = escKind(param)
  return kind === 'can' || kind === 'dshot' ? kind : 'pwm'
})
const chosen = ref<Kind | null>(null)
const kind = computed<Kind>({
  get: () => chosen.value ?? own.value,
  set: (k) => {
    chosen.value = k
    type.value = undefined
  },
})
const type = ref<string | undefined>()
watch(
  () => vehicle.value?.system_id,
  () => {
    chosen.value = null
    type.value = undefined
  },
)
const kinds = computed(() => KINDS.map((value) => ({ value, label: t(`firstSetup.esc.kind.${value}`) })))
const listed = computed(() => (kind.value === 'dshot' ? DSHOT_TYPES : PWM_TYPES))
const types = computed(() =>
  listed.value.map((value) => ({ value: String(value), label: t(`firstSetup.esc.signal.${value}`) })),
)
/** The pick, else the vehicle's own type while it belongs to this kind. */
const shownType = computed(() => {
  const now = pwmType.current.value
  return type.value ?? (now !== null && listed.value.includes(now) ? String(now) : undefined)
})
const wanted = computed(() => {
  if (kind.value === 'can') return escValues('can', PwmType.Normal, param)
  return shownType.value === undefined ? null : escValues(kind.value, Number(shownType.value), param)
})
const io = computed(() => {
  const picked = kind.value === 'dshot' && shownType.value !== undefined ? Number(shownType.value) : null
  const problem = picked === null ? null : ioDshotProblem(param, picked)
  // "Off" is in the review already: Write turns it on.
  return problem === 'off' ? null : problem
})
const canMissing = (names: string) => t('firstSetup.esc.canMissing', { list: names })
const CALIBRATION_STEPS = 6
</script>

<template>
  <SettingsCard
    :title="t('firstSetup.esc.title')"
    :description="t('firstSetup.esc.description')"
    data-testid="esc-card"
  >
    <ReviewAndWrite :wanted="wanted" testid="esc" :missing-text="kind === 'can' ? canMissing : undefined">
      <!-- In here, so it is hidden during the review like the rest of the choice. -->
      <SegmentedControl
        v-model="kind"
        class="self-start"
        :options="kinds"
        :label="t('firstSetup.esc.title')"
      />
      <p class="m-0 text-body-sm text-fg-muted">{{ t(`firstSetup.esc.about.${kind}`) }}</p>
      <SelectField
        v-if="kind !== 'can'"
        class="max-w-sm"
        :model-value="shownType"
        :label="t('firstSetup.esc.type')"
        :options="types"
        :placeholder="t('firstSetup.choose')"
        data-testid="esc-type"
        @update:model-value="(v) => (type = v)"
      />
      <WarningNote v-if="io" :title="t('firstSetup.esc.ioTitle')" data-testid="esc-io">
        {{ t(`firstSetup.check.esc.io_${io}`) }}
      </WarningNote>
    </ReviewAndWrite>

    <div v-if="kind === 'dshot'" class="flex flex-col">
      <ParamField name="SERVO_DSHOT_ESC" />
      <ParamField name="SERVO_BLH_POLES" />
      <ParamField name="SERVO_BLH_BDMASK" :hint="t('firstSetup.esc.bidirectional')" />
    </div>
    <div v-else-if="kind === 'pwm'" class="flex flex-col gap-3" data-testid="esc-calibration">
      <div class="flex flex-col">
        <ParamField name="MOT_PWM_MIN" />
        <ParamField name="MOT_PWM_MAX" />
      </div>
      <WarningNote :title="t('firstSetup.esc.calibration.title')">
        {{ t('firstSetup.esc.calibration.warning') }}
      </WarningNote>
      <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-5 text-body-sm">
        <li v-for="n in CALIBRATION_STEPS" :key="n">{{ t(`firstSetup.esc.calibration.step${n}`) }}</li>
      </ol>
      <p class="m-0 text-body-sm text-fg-muted">{{ t('firstSetup.esc.calibration.source') }}</p>
    </div>
    <div v-else class="flex flex-col">
      <ParamField name="CAN_D1_UC_ESC_BM" />
      <ParamField name="CAN_D1_UC_ESC_OF" />
    </div>
  </SettingsCard>
</template>
