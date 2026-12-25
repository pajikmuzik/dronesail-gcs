<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl, StateView } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import { listedOptions } from '../parameters/paramView'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { decodeDeviceId } from '../shared/decodeDeviceId'
import LiveChart from '../shared/LiveChart.vue'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useHistory } from '../shared/useHistory'
import { usePageStreams } from '../shared/usePageStreams'
import CalibrationLeaveGuard from './CalibrationLeaveGuard.vue'
import CompassCalibrationCard from './CompassCalibrationCard.vue'
import {
  COMPASS_PARAMS,
  HISTORY_SAMPLES,
  IMU_PERIOD_MS,
  axisSeries,
  deviceText,
  fixed,
  magnitude,
} from './sensorView'
import { useCalibration } from './useCalibration'

/**
 * Sensors › Compass: compasses 1–3 with their device, mounting, use and
 * orientation, and the live field of the chosen one (`RAW_IMU`,
 * `SCALED_IMU2/3` magnetometer fields), its calibration (ADR 0012) and
 * the settings.
 */
const { t } = useI18n()
const meta = useParamMetaStore()
const { vehicle, telemetry, isStale, param, paramsLoaded } = useSetupVehicle({ withParams: true })
usePageStreams('sensors')
usePageStreams('calibration')
const { compass } = useCalibration()
const unfinished = computed(() => {
  const stage = compass.value?.stage
  return stage === 'running' ? 'compass' : stage === 'review' ? 'review' : null
})

const INDEXES = [0, 1, 2] as const

/** A listed value as its metadata label ("External"), else the number, else "—". */
function optionText(name: string | undefined): string {
  if (!name) return '—'
  const value = param(name)
  if (value === null) return '—'
  return listedOptions(meta.of(name)).find((o) => o.value === value)?.label ?? String(value)
}

const compasses = computed(() => telemetry.value?.compasses ?? [])
const rows = computed(() =>
  INDEXES.flatMap((i) => {
    const live = compasses.value.find((c) => c.index === i) ?? null
    const id = decodeDeviceId(param(COMPASS_PARAMS.devId[i]), 'compass')
    // Always three rows, so the table never grows when data arrives; an empty
    // slot (device ID 0 once the parameters are in) is marked, not hidden.
    const empty = !live && !id && paramsLoaded.value
    const stale = live !== null && isStale(live.age_ms, IMU_PERIOD_MS)
    const use = param(COMPASS_PARAMS.use[i])
    return [
      {
        index: i,
        device: id ? deviceText(id, t) : empty ? t('sensors.compass.empty') : '—',
        mounting: optionText(COMPASS_PARAMS.external[i]),
        used: use === null ? '—' : use !== 0 ? t('sensors.yes') : t('sensors.no'),
        orientation: optionText(COMPASS_PARAMS.orient[i]),
        field: live ? fixed(magnitude(live.field_ut), 1) : '—',
        stale,
        empty,
      },
    ]
  }),
)

const selected = ref<'0' | '1' | '2'>('0')
const options = computed(() =>
  INDEXES.map((i) => ({
    value: String(i) as '0' | '1' | '2',
    label: t('sensors.compass.name', { n: i + 1 }),
  })),
)
const shortOptions = computed(() =>
  INDEXES.map((i) => ({ value: String(i) as '0' | '1' | '2', label: String(i + 1) })),
)
const chosen = computed(() => compasses.value.find((c) => c.index === Number(selected.value)) ?? null)
const chosenStale = computed(() => chosen.value !== null && isStale(chosen.value.age_ms, IMU_PERIOD_MS))
const field = useHistory(
  () => (chosen.value && !chosenStale.value ? chosen.value.field_ut : undefined),
  HISTORY_SAMPLES,
  () => `${vehicle.value?.system_id}/${selected.value}`,
)
const chosenParams = computed(() => {
  const i = Number(selected.value)
  return [COMPASS_PARAMS.use[i], COMPASS_PARAMS.external[i], COMPASS_PARAMS.orient[i]].filter(
    (n) => n !== undefined,
  )
})
const fieldSeries = computed(() => axisSeries(field.value, t))
</script>

<template>
  <div class="flex flex-col gap-5" data-testid="compass-page">
    <SettingsCard v-if="!vehicle">
      <StateView :title="t('setup.noVehicleTitle')" :description="t('sensors.noVehicle')" />
    </SettingsCard>
    <template v-else>
      <SettingsCard :title="t('sensors.compass.list')" :description="t('sensors.compass.listHint')">
        <div class="overflow-x-auto">
          <table class="w-full border-collapse text-body-sm">
            <thead class="text-left text-caption text-fg-muted">
              <tr class="border-b border-line">
                <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.compass') }}</th>
                <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.device') }}</th>
                <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.mounting') }}</th>
                <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.used') }}</th>
                <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.orientation') }}</th>
                <th class="py-2 text-right font-medium">{{ t('sensors.compass.col.field') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="row in rows"
                :key="row.index"
                class="h-hit border-b border-line last:border-0"
                :class="row.empty && 'text-fg-subtle'"
                :data-testid="`compass-row-${row.index}`"
              >
                <td class="pr-4 font-medium">{{ t('sensors.compass.name', { n: row.index + 1 }) }}</td>
                <td class="pr-4">{{ row.device }}</td>
                <td class="pr-4">{{ row.mounting }}</td>
                <td class="pr-4">{{ row.used }}</td>
                <td class="pr-4">{{ row.orientation }}</td>
                <td class="text-right tabular-nums" :class="row.stale && 'text-warn'">
                  {{ row.field === '—' ? '—' : `${row.field} ${t('units.ut')}` }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </SettingsCard>

      <CompassCalibrationCard />

      <SettingsCard :title="t('sensors.compass.field')" :description="t('sensors.compass.fieldHint')">
        <template #actions>
          <SegmentedControl v-model="selected" :options="options" :label="t('sensors.compass.pick')" />
        </template>
        <LiveChart
          :series="fieldSeries"
          :capacity="HISTORY_SAMPLES"
          :unit="t('units.ut')"
          :digits="1"
          :min-extent="50"
          :stale="chosenStale"
          :label="t('sensors.compass.field')"
        />
      </SettingsCard>

      <ParamsReady>
        <div class="grid items-start gap-5 2xl:grid-cols-2">
          <SettingsCard
            :title="t('sensors.compass.settingsOf', { n: Number(selected) + 1 })"
            :description="t('sensors.compass.settingsHint')"
            data-testid="compass-settings"
          >
            <template #actions>
              <SegmentedControl
                v-model="selected"
                :options="shortOptions"
                :label="t('sensors.compass.pick')"
              />
            </template>
            <div class="flex flex-col">
              <ParamField v-for="name in chosenParams" :key="name" :name="name" />
            </div>
          </SettingsCard>
          <SettingsCard :title="t('sensors.compass.setup')">
            <div class="flex flex-col">
              <ParamField name="COMPASS_ENABLE" />
              <ParamField name="COMPASS_AUTODEC" />
              <ParamField name="COMPASS_DEC" />
              <ParamField name="COMPASS_AUTO_ROT" />
              <ParamField name="COMPASS_CAL_FIT" />
            </div>
          </SettingsCard>
        </div>
      </ParamsReady>
      <CalibrationLeaveGuard :of="unfinished" />
    </template>
  </div>
</template>
