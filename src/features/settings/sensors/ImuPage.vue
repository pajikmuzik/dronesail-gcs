<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl, StateView } from '@/ui'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import LiveChart, { type ChartSeries } from '../shared/LiveChart.vue'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useHistory } from '../shared/useHistory'
import { usePageStreams } from '../shared/usePageStreams'
import AccelCalibrationCard from './AccelCalibrationCard.vue'
import CalibrationLeaveGuard from './CalibrationLeaveGuard.vue'
import LevelCard from './LevelCard.vue'
import { useCalibration } from './useCalibration'
import { IMU_PERIOD_MS, HISTORY_SAMPLES, axisSeries } from './sensorView'

/**
 * Sensors › IMU: live accelerometer and gyro of IMU 1–3 (`RAW_IMU`,
 * `SCALED_IMU2/3`, requested while this page is open), the accelerometer and
 * level calibration (ADR 0012) and the board's orientation.
 */
const { t } = useI18n()
const { vehicle, telemetry, isStale } = useSetupVehicle()
const { accelRunning } = useCalibration()
usePageStreams('sensors')

const INDEXES = ['0', '1', '2'] as const
type Index = (typeof INDEXES)[number]
const selected = ref<Index>('0')
const options = computed(() =>
  INDEXES.map((i) => ({ value: i, label: t('sensors.imu.name', { n: Number(i) + 1 }) })),
)

const imu = computed(() => telemetry.value?.imus.find((m) => m.index === Number(selected.value)) ?? null)
const stale = computed(() => imu.value !== null && isStale(imu.value.age_ms, IMU_PERIOD_MS))
const fresh = () => (imu.value && !stale.value ? imu.value : undefined)

const key = () => `${vehicle.value?.system_id}/${selected.value}`
const accel = useHistory(() => fresh() && (fresh()?.accel_mps2 ?? null), HISTORY_SAMPLES, key)
const RAD_TO_DEG = 180 / Math.PI
const gyro = useHistory(
  () => fresh() && (fresh()?.gyro_radps.map((v) => (v === null ? null : v * RAD_TO_DEG)) ?? null),
  HISTORY_SAMPLES,
  key,
)

const accelSeries = computed<ChartSeries[]>(() => axisSeries(accel.value, t))
const gyroSeries = computed<ChartSeries[]>(() => axisSeries(gyro.value, t))

const status = computed(() => {
  if (!imu.value) return t('sensors.imu.noData')
  if (stale.value) return t('sensors.stale')
  const c = imu.value.temperature_c
  return c === null || c === undefined
    ? t('sensors.imu.noTemperature')
    : t('sensors.imu.temperature', { c: c.toFixed(1) })
})
</script>

<template>
  <div class="flex flex-col gap-5" data-testid="imu-page">
    <SettingsCard v-if="!vehicle">
      <StateView :title="t('setup.noVehicleTitle')" :description="t('sensors.noVehicle')" />
    </SettingsCard>
    <template v-else>
      <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <SegmentedControl v-model="selected" :options="options" :label="t('sensors.imu.pick')" />
        <p
          class="m-0 text-body-sm tabular-nums"
          :class="stale ? 'text-warn' : 'text-fg-muted'"
          data-testid="imu-status"
        >
          {{ status }}
        </p>
      </div>
      <div class="grid gap-5 xl:grid-cols-2">
        <!-- min-extent 12 m/s² puts the scale at ±20, so gravity sits mid-axis, not on the edge. -->
        <SettingsCard :title="t('sensors.imu.accel')" :description="t('sensors.imu.accelHint')">
          <LiveChart
            :series="accelSeries"
            :capacity="HISTORY_SAMPLES"
            :unit="t('units.mps2')"
            :min-extent="12"
            :stale="stale"
            :label="t('sensors.imu.accel')"
          />
        </SettingsCard>
        <SettingsCard :title="t('sensors.imu.gyro')" :description="t('sensors.imu.gyroHint')">
          <LiveChart
            :series="gyroSeries"
            :capacity="HISTORY_SAMPLES"
            :unit="t('units.degps')"
            :digits="1"
            :min-extent="5"
            :stale="stale"
            :label="t('sensors.imu.gyro')"
          />
        </SettingsCard>
      </div>
      <div class="grid gap-5 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <AccelCalibrationCard />
        <LevelCard />
      </div>
      <ParamsReady>
        <SettingsCard :title="t('sensors.imu.setup')" :description="t('sensors.imu.setupHint')">
          <div class="flex flex-col">
            <ParamField name="AHRS_ORIENTATION" />
            <ParamField name="INS_USE" />
            <ParamField name="INS_USE2" />
            <ParamField name="INS_USE3" />
            <ParamField name="INS_ENABLE_MASK" />
            <ParamField name="INS_GYR_CAL" />
          </div>
        </SettingsCard>
      </ParamsReady>
      <CalibrationLeaveGuard :of="accelRunning ? 'accel' : null" />
    </template>
  </div>
</template>
