<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useUnits } from '@/composables/useUnits'
import LiveChart, { type ChartSeries } from '../shared/LiveChart.vue'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useHistory } from '../shared/useHistory'
import { usePageStreams } from '../shared/usePageStreams'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SensorGate from './SensorGate.vue'
import StatTile from './StatTile.vue'
import { HISTORY_SAMPLES, RANGING_PERIOD_MS, SENSOR_TONE, axisSeries, sensorState } from './sensorView'

/**
 * Sensors › Optical Flow: `FLOW_*` and what the sensor sees
 * (`OPTICAL_FLOW`, requested while this page is open; ArduPilot sends it
 * only while the sensor is healthy).
 */
const { t } = useI18n()
const units = useUnits()
const { vehicle, telemetry, isStale } = useSetupVehicle()
usePageStreams('ranging')

const state = computed(() => sensorState(telemetry.value?.health ?? null, 'OPTICAL_FLOW'))
const flow = computed(() => telemetry.value?.optical_flow ?? null)
const stale = computed(() => flow.value !== null && isStale(flow.value.age_ms, RANGING_PERIOD_MS))
const fresh = () => (flow.value && !stale.value ? flow.value : undefined)

const RAD_TO_DEG = 180 / Math.PI
const degrees = (v: readonly (number | null)[]) => v.map((x) => (x === null ? null : x * RAD_TO_DEG))
const key = () => vehicle.value?.system_id
const seen = useHistory(() => fresh() && degrees(fresh()!.flow_radps), HISTORY_SAMPLES, key)
const moved = useHistory(() => fresh() && degrees(fresh()!.compensated_radps), HISTORY_SAMPLES, key)
const charts = computed<{ key: string; series: ChartSeries[] }[]>(() => [
  { key: 'seen', series: axisSeries(seen.value, t).slice(0, 2) },
  { key: 'moved', series: axisSeries(moved.value, t).slice(0, 2) },
])

const height = computed(() => {
  const h = units.altitude(flow.value?.ground_distance_m ?? null, 2)
  return h.value === null ? '—' : `${h.text} ${h.unit}`
})
const note = computed(() =>
  stale.value ? t('sensors.stale') : flow.value ? t('sensors.live') : t('sensors.flow.noData'),
)
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="flow-page">
      <SensorGate type="FLOW_TYPE" detail="FLOW_FXSCALER">
        <div class="grid grid-cols-3 gap-3">
          <StatTile
            :class="vehicle?.stale && 'opacity-55'"
            :label="t('sensors.flow.state')"
            :value="t(`sensors.state.${state}`)"
            :tone="SENSOR_TONE[state]"
            :note="note"
            data-testid="flow-state"
          />
          <StatTile
            :class="stale && 'opacity-55'"
            :label="t('sensors.flow.quality')"
            :value="flow?.quality?.toString() ?? '—'"
            :note="t('sensors.flow.qualityHint')"
            data-testid="flow-quality"
          />
          <StatTile
            :class="stale && 'opacity-55'"
            :label="t('sensors.flow.height')"
            :value="height"
            :note="t('sensors.flow.heightHint')"
            data-testid="flow-height"
          />
        </div>
        <div class="grid gap-5 xl:grid-cols-2">
          <SettingsCard
            v-for="c in charts"
            :key="c.key"
            :title="t(`sensors.flow.${c.key}`)"
            :description="t(`sensors.flow.${c.key}Hint`)"
          >
            <LiveChart
              :series="c.series"
              :capacity="HISTORY_SAMPLES"
              :unit="t('units.degps')"
              :digits="1"
              :min-extent="10"
              :stale="stale"
              :label="t(`sensors.flow.${c.key}`)"
            />
          </SettingsCard>
        </div>
        <div class="grid items-start gap-5 2xl:grid-cols-2">
          <SettingsCard :title="t('sensors.flow.setup')" :description="t('sensors.flow.setupHint')">
            <div class="flex flex-col">
              <ParamField name="FLOW_FXSCALER" />
              <ParamField name="FLOW_FYSCALER" />
              <ParamField name="FLOW_ORIENT_YAW" />
              <ParamField name="FLOW_OPTIONS" />
              <ParamField name="FLOW_ADDR" />
            </div>
          </SettingsCard>
          <SettingsCard :title="t('sensors.place.title')" :description="t('sensors.place.hint')">
            <div class="flex flex-col">
              <ParamField v-for="a in ['X', 'Y', 'Z']" :key="a" :name="`FLOW_POS_${a}`" />
            </div>
          </SettingsCard>
        </div>
      </SensorGate>
    </div>
  </ParamsReady>
</template>
