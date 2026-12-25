<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { useParamsStore } from '@/stores/params'
import LiveChart, { type ChartSeries } from '../shared/LiveChart.vue'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useHistory } from '../shared/useHistory'
import { usePageStreams } from '../shared/usePageStreams'
import { useParamValue } from '../shared/useParamValue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SensorGate from './SensorGate.vue'
import StatTile from './StatTile.vue'
import { HISTORY_SAMPLES, RANGING_PERIOD_MS } from './sensorView'

/**
 * Sensors › Rangefinder: `RNGFNDn_*` of one of up to ten rangefinders and
 * its live distance (`DISTANCE_SENSOR`, requested while this page is open;
 * nothing arrives from one that is not connected).
 */
const { t } = useI18n()
const units = useUnits()
const params = useParamsStore()
const { vehicle, telemetry, isStale, param } = useSetupVehicle()
usePageStreams('ranging')

/** ArduPilot names the tenth instance `RNGFNDA_`. */
const NAMES = ['1', '2', '3', '4', '5', '6', '7', '8', '9', 'A'] as const
type Name = (typeof NAMES)[number]
const typeOf = (n: Name) => `RNGFND${n}_TYPE`
const options = computed(() => {
  const listed = NAMES.filter((n) => params.current?.params.some((p) => p.name === typeOf(n)))
  return listed.map((n) => ({ value: n, label: String(NAMES.indexOf(n) + 1) }))
})
const inUse = computed(() => NAMES.filter((n) => (param(typeOf(n)) ?? 0) !== 0))
const inUseText = computed(() =>
  inUse.value.length === 0
    ? t('sensors.range.noneSet')
    : t('sensors.range.set', { list: inUse.value.map((n) => NAMES.indexOf(n) + 1).join(', ') }),
)
const picked = ref<Name>('1')

const index = computed(() => NAMES.indexOf(picked.value))
const range = computed(() => telemetry.value?.rangefinders.find((r) => r.index === index.value) ?? null)
const stale = computed(() => range.value !== null && isStale(range.value.age_ms, RANGING_PERIOD_MS))
const withUnit = (m: number | null | undefined, digits = 2) => {
  const f = units.distanceFine(m, digits)
  return f.value === null ? '—' : `${f.text} ${f.unit}`
}
const outside = computed(() => {
  const r = range.value
  if (!r || r.distance_m === null) return false
  return (r.min_m !== null && r.distance_m < r.min_m) || (r.max_m !== null && r.distance_m > r.max_m)
})
const note = computed(() => {
  if (!range.value) return t('sensors.range.noData')
  if (stale.value) return t('sensors.stale')
  if (range.value.signal_invalid) return t('sensors.range.invalid')
  return outside.value ? t('sensors.range.outside') : t('sensors.range.inside')
})
const tone = computed(() =>
  !range.value ? undefined : stale.value || range.value.signal_invalid || outside.value ? 'warn' : 'ok',
)
const span = computed(() =>
  range.value ? `${withUnit(range.value.min_m)} – ${withUnit(range.value.max_m, 1)}` : '—',
)
const quality = computed(() => {
  const q = range.value?.quality_pct
  return q === null || q === undefined ? '—' : `${q} %`
})
const orient = useParamValue(() => `RNGFND${picked.value}_ORIENT`)
const facing = computed(() => {
  const value = orient.current.value
  if (value === null) return '—'
  return orient.options.value.find((o) => o.value === value)?.label ?? String(value)
})

const distance = useHistory(
  () => (range.value && !stale.value ? units.distanceFine(range.value.distance_m, 2).value : undefined),
  HISTORY_SAMPLES,
  () => `${vehicle.value?.system_id}/${picked.value}/${units.altitudeUnit.value}`,
)
const series = computed<ChartSeries[]>(() => [
  { key: 'distance', label: t('sensors.range.distance'), color: 'chart-1', values: distance.value },
])

/** Used by some drivers only (analog and PWM sensors, CAN, one maker's models). */
const DRIVER = [
  'PIN',
  'SCALING',
  'OFFSET',
  'FUNCTION',
  'RMETRIC',
  'STOP_PIN',
  'PWRRNG',
  'ADDR',
  'RECV_ID',
  'SNR_MIN',
  'WSP_MAVG',
  'WSP_MEDF',
  'WSP_FRQ',
  'WSP_AVG',
  'WSP_THR',
  'WSP_BAUD',
  'GRF_RET',
  'GRF_ST',
  'GRF_RATE',
] as const
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="rangefinder-page">
      <div v-if="options.length > 0" class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <SegmentedControl v-model="picked" :options="options" :label="t('sensors.range.pick')" />
        <p class="m-0 text-body-sm text-fg-muted" data-testid="range-in-use">{{ inUseText }}</p>
      </div>
      <SensorGate :type="typeOf(picked)" :detail="`RNGFND${picked}_MAX`">
        <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
          <StatTile
            :class="stale && 'opacity-55'"
            :label="t('sensors.range.distance')"
            :value="withUnit(range?.distance_m)"
            :tone="tone"
            :note="note"
            data-testid="range-distance"
          />
          <StatTile
            :label="t('sensors.range.span')"
            :value="span"
            :note="t('sensors.range.spanHint')"
            data-testid="range-span"
          />
          <StatTile
            :class="stale && 'opacity-55'"
            :label="t('sensors.range.quality')"
            :value="quality"
            :note="t('sensors.range.qualityHint')"
            data-testid="range-quality"
          />
          <StatTile
            :label="t('sensors.range.facing')"
            :value="facing"
            :note="t('sensors.range.facingHint')"
            data-testid="range-facing"
          />
        </div>
        <SettingsCard :title="t('sensors.range.chart')" :description="t('sensors.range.chartHint')">
          <LiveChart
            :series="series"
            :capacity="HISTORY_SAMPLES"
            :unit="units.altitudeUnit.value"
            range="zero"
            :min-extent="1"
            :stale="stale"
            :label="t('sensors.range.chart')"
          />
        </SettingsCard>
        <div class="grid items-start gap-5 2xl:grid-cols-2">
          <div class="flex flex-col gap-5">
            <SettingsCard :title="t('sensors.range.setup', { n: index + 1 })">
              <div class="flex flex-col">
                <ParamField
                  v-for="s in ['ORIENT', 'MIN', 'MAX', 'GNDCLR']"
                  :key="`${picked}-${s}`"
                  :name="`RNGFND${picked}_${s}`"
                />
                <ParamField name="RNGFND_FILT" :label="t('sensors.range.filter')" />
              </div>
            </SettingsCard>
            <SettingsCard :title="t('sensors.place.title')" :description="t('sensors.place.hint')">
              <div class="flex flex-col">
                <ParamField
                  v-for="a in ['X', 'Y', 'Z']"
                  :key="`${picked}-${a}`"
                  :name="`RNGFND${picked}_POS_${a}`"
                />
              </div>
            </SettingsCard>
          </div>
          <SettingsCard :title="t('sensors.range.driver')" :description="t('sensors.range.driverHint')">
            <div class="flex flex-col">
              <ParamField v-for="s in DRIVER" :key="`${picked}-${s}`" :name="`RNGFND${picked}_${s}`" />
            </div>
          </SettingsCard>
        </div>
      </SensorGate>
    </div>
  </ParamsReady>
</template>
