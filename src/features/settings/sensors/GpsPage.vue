<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl, StateView } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { HDOP_WARN, gpsStatus } from '@/features/live/tileStatus'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import LiveChart, { type ChartSeries } from '../shared/LiveChart.vue'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useHistory } from '../shared/useHistory'
import GpsScatter, { type Fix } from './GpsScatter.vue'
import { usePageStreams } from '../shared/usePageStreams'
import { GPS_PERIOD_MS, HISTORY_SAMPLES, fixed } from './sensorView'

/**
 * Sensors › GPS: fix, satellites, accuracy, satellite trend, position
 * scatter and position of GPS 1 (`GPS_RAW_INT`) or GPS 2 (`GPS2_RAW`,
 * requested while this page is open), with the receiver settings.
 */
const { t } = useI18n()
const units = useUnits()
const { vehicle, telemetry, isStale, param } = useSetupVehicle()
usePageStreams('sensors')

const selected = ref<'1' | '2'>('1')
const options = computed(() => [
  { value: '1' as const, label: t('sensors.gps.name', { n: 1 }) },
  { value: '2' as const, label: t('sensors.gps.name', { n: 2 }) },
])
const gps = computed(() => (selected.value === '1' ? telemetry.value?.gps : telemetry.value?.gps2) ?? null)
const stale = computed(() => gps.value !== null && isStale(gps.value.age_ms, GPS_PERIOD_MS))
const fresh = () => (gps.value && !stale.value ? gps.value : undefined)

const key = () => `${vehicle.value?.system_id}/${selected.value}`
const satellites = useHistory(() => fresh() && (fresh()?.satellites ?? null), HISTORY_SAMPLES, key)
const fixes = useHistory<Fix>(
  () => {
    const g = fresh()
    if (!g) return undefined
    return g.lat_deg !== null && g.lat_deg !== undefined && g.lon_deg !== null && g.lon_deg !== undefined
      ? { lat: g.lat_deg, lon: g.lon_deg }
      : null
  },
  HISTORY_SAMPLES,
  key,
)
const satelliteSeries = computed<ChartSeries[]>(() => [
  { key: 'sats', label: t('sensors.gps.satellites'), color: 'chart-1', values: satellites.value },
])

/** DOP bars run 0…5; above the Live tile's HDOP limit they turn amber (the number says it too). */
const DOP_FULL = 5
type Tone = 'ok' | 'warn' | 'bad' | undefined
const toneText: Record<NonNullable<Tone>, string> = { ok: 'text-ok', warn: 'text-warn', bad: 'text-bad' }
const toneFill: Record<NonNullable<Tone>, string> = { ok: 'bg-ok', warn: 'bg-warn', bad: 'bg-bad' }
const dopTone = (v: number | null | undefined): Tone =>
  v === null || v === undefined ? undefined : v > HDOP_WARN ? 'warn' : 'ok'

const withUnit = (f: { text: string; unit: string }) => (f.text === '—' ? '—' : `${f.text} ${f.unit}`)
interface Stat {
  key: string
  label: string
  value: string
  tone?: Tone
  /** HDOP and VDOP also get a bar; `null` while unknown. */
  dop?: number | null
}
const stats = computed<Stat[]>(() => {
  const g = gps.value
  const status = g ? gpsStatus(g) : undefined
  return [
    {
      key: 'fix',
      label: t('sensors.gps.fix'),
      value: g ? t(`live.gpsFix.${g.fix}`) : '—',
      tone: status,
    },
    { key: 'sats', label: t('sensors.gps.satellites'), value: g?.satellites?.toString() ?? '—' },
    { key: 'hdop', label: t('sensors.gps.hdop'), value: fixed(g?.hdop, 2), dop: g?.hdop ?? null },
    { key: 'vdop', label: t('sensors.gps.vdop'), value: fixed(g?.vdop, 2), dop: g?.vdop ?? null },
    { key: 'hacc', label: t('sensors.gps.hAcc'), value: withUnit(units.altitude(g?.h_acc_m ?? null, 2)) },
    { key: 'vacc', label: t('sensors.gps.vAcc'), value: withUnit(units.altitude(g?.v_acc_m ?? null, 2)) },
  ]
})
const position = computed(() => {
  const g = gps.value
  return [
    { key: 'lat', label: t('sensors.gps.lat'), value: fixed(g?.lat_deg, 7) },
    { key: 'lon', label: t('sensors.gps.lon'), value: fixed(g?.lon_deg, 7) },
    { key: 'alt', label: t('sensors.gps.alt'), value: withUnit(units.altitude(g?.alt_msl_m ?? null, 1)) },
    {
      key: 'speed',
      label: t('sensors.gps.speed'),
      value: withUnit(units.speed(g?.groundspeed_mps ?? null, 1)),
    },
    {
      key: 'course',
      label: t('sensors.gps.course'),
      value: g?.course_deg === null || g?.course_deg === undefined ? '—' : `${g.course_deg.toFixed(0)}°`,
    },
  ]
})

const settings = computed(() =>
  ['TYPE', 'GNSS_MODE', 'RATE_MS', 'DELAY_MS', 'POS_X', 'POS_Y', 'POS_Z'].map(
    (suffix) => `GPS${selected.value}_${suffix}`,
  ),
)
const SHARED = ['GPS_AUTO_CONFIG', 'GPS_AUTO_SWITCH', 'GPS_PRIMARY', 'GPS_SBAS_MODE', 'GPS_SAVE_CFG']
/** GPS 2 is configured off (and sends nothing): say so instead of an empty page. */
const secondOff = computed(
  () => selected.value === '2' && gps.value === null && (param('GPS2_TYPE') ?? param('GPS_TYPE2')) === 0,
)
</script>

<template>
  <div class="flex flex-col gap-5" data-testid="gps-page">
    <SettingsCard v-if="!vehicle">
      <StateView :title="t('setup.noVehicleTitle')" :description="t('sensors.noVehicle')" />
    </SettingsCard>
    <template v-else>
      <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <SegmentedControl v-model="selected" :options="options" :label="t('sensors.gps.pick')" />
        <p class="m-0 text-body-sm" :class="stale ? 'text-warn' : 'text-fg-muted'" data-testid="gps-status">
          {{
            stale
              ? t('sensors.stale')
              : secondOff
                ? t('sensors.gps.off')
                : gps
                  ? t('sensors.gps.live')
                  : t('sensors.gps.noData')
          }}
        </p>
      </div>

      <SettingsCard v-if="secondOff" data-testid="gps-off">
        <StateView :title="t('sensors.gps.secondOff')" :description="t('sensors.gps.secondOffHint')" />
      </SettingsCard>
      <template v-else>
        <div class="grid grid-cols-3 gap-3 xl:grid-cols-6" :class="stale && 'opacity-55'">
          <div
            v-for="s in stats"
            :key="s.key"
            class="flex min-h-20 flex-col justify-between gap-1 rounded-md bg-surface p-3 shadow-sm"
            :data-testid="`gps-stat-${s.key}`"
          >
            <span class="text-caption text-fg-muted">{{ s.label }}</span>
            <span
              class="truncate text-title-sm font-semibold tabular-nums"
              :class="s.tone && toneText[s.tone]"
            >
              {{ s.value }}
            </span>
            <span
              v-if="s.dop !== undefined"
              class="h-1 w-full overflow-hidden rounded-full bg-surface-3"
              aria-hidden="true"
            >
              <span
                v-if="s.dop !== null && s.dop !== undefined"
                class="block h-full rounded-full"
                :class="toneFill[dopTone(s.dop) ?? 'ok']"
                :style="{ width: `${Math.min(1, s.dop / DOP_FULL) * 100}%` }"
              />
            </span>
          </div>
        </div>

        <div class="grid gap-5 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
          <SettingsCard :title="t('sensors.gps.trend')" :description="t('sensors.gps.trendHint')">
            <LiveChart
              :series="satelliteSeries"
              :capacity="HISTORY_SAMPLES"
              :unit="t('sensors.gps.satellitesUnit')"
              :digits="0"
              range="zero"
              :min-extent="10"
              :stale="stale"
              :label="t('sensors.gps.trend')"
            />
          </SettingsCard>
          <SettingsCard :title="t('sensors.gps.scatter')" :description="t('sensors.gps.scatterHint')">
            <GpsScatter :fixes="fixes" :stale="stale" />
          </SettingsCard>
        </div>
      </template>

      <div
        class="grid items-start gap-5"
        :class="!secondOff && '2xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]'"
      >
        <SettingsCard v-if="!secondOff" :title="t('sensors.gps.position')">
          <dl class="m-0 flex flex-col" :class="stale && 'opacity-55'">
            <div
              v-for="row in position"
              :key="row.key"
              class="flex min-h-hit items-center justify-between gap-4 border-b border-line py-1.5 last:border-0"
            >
              <dt class="text-body-sm text-fg-muted">{{ row.label }}</dt>
              <dd class="m-0 text-body-sm font-medium tabular-nums" :data-testid="`gps-pos-${row.key}`">
                {{ row.value }}
              </dd>
            </div>
          </dl>
        </SettingsCard>
        <ParamsReady>
          <div class="flex flex-col gap-5">
            <SettingsCard :title="t('sensors.gps.settingsOf', { n: selected })" data-testid="gps-settings">
              <!-- With GPS 2 off the vehicle lists only its type. -->
              <div class="flex flex-col">
                <ParamField v-for="name in settings" :key="name" :name="name" />
              </div>
            </SettingsCard>
            <SettingsCard :title="t('sensors.gps.both')">
              <div class="flex flex-col">
                <ParamField v-for="name in SHARED" :key="name" :name="name" />
              </div>
            </SettingsCard>
          </div>
        </ParamsReady>
      </div>
    </template>
  </div>
</template>
