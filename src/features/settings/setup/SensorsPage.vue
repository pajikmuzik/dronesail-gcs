<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { StateView } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { VIBRATION_BAD_MPS2, VIBRATION_WARN_MPS2, gpsStatus } from '@/features/live/tileStatus'
import type { VehicleTelemetry } from '@/services/gcsApi'
import SettingsCard from '../shared/SettingsCard.vue'
import { useSetupVehicle } from './useSetupVehicle'

/**
 * Live, read-only sensor status: `SYS_STATUS` sensor bits, GPS, EKF,
 * vibration and board power, one card each. Unknown values are "—"; a late
 * topic dims its card and says so in the card's title row, so nothing moves.
 * The four small cards sit in two columns that each end at the same line,
 * so no hole opens beside the taller EKF card.
 */
const { t, te } = useI18n()
const units = useUnits()
const { vehicle, telemetry, isStale } = useSetupVehicle()

type SensorHealth = NonNullable<VehicleTelemetry['health']>['sensors'][number]
type EkfFlags = NonNullable<VehicleTelemetry['ekf']>['flags']
type Tone = 'ok' | 'warn' | 'bad' | undefined
interface Row {
  label: string
  value: string
  tone?: Tone
}

/** Requested periods (`gcs-core` streams, normal profile). */
const PERIOD_MS = { health: 1000, gps: 500, ekf: 500, vibration: 1000, power: 2000 } as const
/** ArduPilot / Mission Planner EKF variance levels. */
const EKF_WARN = 0.5
const EKF_BAD = 0.8

const UNKNOWN = '—'
const fixed = (v: number | null | undefined, digits: number) =>
  v === null || v === undefined || !Number.isFinite(v) ? UNKNOWN : v.toFixed(digits)
const withUnit = (text: string, unit: string) => (text === UNKNOWN ? UNKNOWN : `${text} ${unit}`)
const toneClass = (tone: Tone) =>
  tone === 'bad' ? 'text-bad' : tone === 'warn' ? 'text-warn' : tone === 'ok' ? 'text-ok' : ''
const dotClass = (tone: Tone) => (tone === 'bad' ? 'bg-bad' : tone === 'ok' ? 'bg-ok' : 'bg-fg-subtle')

const tm = computed(() => telemetry.value)
const health = computed(() => tm.value?.health ?? null)

const sensorName = (name: string) =>
  te(`setup.sensors.names.${name}`) ? t(`setup.sensors.names.${name}`) : name
function sensorState(s: SensorHealth): { label: string; tone: Tone } {
  if (!s.enabled) return { label: t('setup.sensors.state.disabled'), tone: undefined }
  return s.healthy
    ? { label: t('setup.sensors.state.healthy'), tone: 'ok' }
    : { label: t('setup.sensors.state.unhealthy'), tone: 'bad' }
}
const sensors = computed(() => (health.value?.sensors ?? []).map((s) => ({ ...s, state: sensorState(s) })))

const gpsRows = computed<Row[]>(() => {
  const gps = tm.value?.gps ?? null
  const acc = (m: number | null | undefined) => {
    const f = units.altitude(m, 1)
    return withUnit(f.text, f.unit)
  }
  return [
    {
      label: t('setup.sensors.fix'),
      value: gps ? t(`live.gpsFix.${gps.fix}`) : UNKNOWN,
      tone: gpsStatus(gps),
    },
    { label: t('setup.sensors.satellites'), value: gps?.satellites?.toString() ?? UNKNOWN },
    { label: t('setup.sensors.hdop'), value: fixed(gps?.hdop, 2) },
    { label: t('setup.sensors.vdop'), value: fixed(gps?.vdop, 2) },
    { label: t('setup.sensors.hAcc'), value: acc(gps?.h_acc_m) },
    { label: t('setup.sensors.vAcc'), value: acc(gps?.v_acc_m) },
  ]
})

const ekf = computed(() => tm.value?.ekf ?? null)
const varianceTone = (v: number | null | undefined): Tone =>
  v === null || v === undefined ? undefined : v >= EKF_BAD ? 'bad' : v >= EKF_WARN ? 'warn' : 'ok'
const ekfRows = computed<Row[]>(() => {
  const e = ekf.value
  const row = (key: string, v: number | null | undefined): Row => ({
    label: t(`setup.sensors.variance.${key}`),
    value: fixed(v, 2),
    tone: varianceTone(v),
  })
  return [
    row('velocity', e?.velocity_variance),
    row('posHoriz', e?.pos_horiz_variance),
    row('posVert', e?.pos_vert_variance),
    row('compass', e?.compass_variance),
    row('terrain', e?.terrain_alt_variance),
  ]
})
/** `EKF_STATUS_FLAGS` in the order the UI lists them. */
const FLAG_KEYS = [
  'attitude',
  'velocity_horiz',
  'velocity_vert',
  'pos_horiz_rel',
  'pos_horiz_abs',
  'pos_vert_abs',
  'pos_vert_agl',
  'pred_pos_horiz_rel',
  'pred_pos_horiz_abs',
  'const_pos_mode',
  'uninitialized',
  'gps_glitching',
] as const satisfies readonly (keyof EkfFlags)[]
/**
 * Flags that mean a problem when set. The others say which estimates the EKF
 * provides; an unset one is normal while it settles, so it is only shown
 * hollow, not as a warning.
 */
const BAD_WHEN_SET: readonly (keyof EkfFlags)[] = ['const_pos_mode', 'uninitialized', 'gps_glitching']
const ekfFlags = computed(() => {
  const flags = ekf.value?.flags
  if (!flags) return []
  return FLAG_KEYS.map((key) => {
    const set = flags[key]
    return { key, label: t(`setup.sensors.flag.${key}`), set, bad: BAD_WHEN_SET.includes(key) && set }
  })
})

const vibrationTone = (mps2: number | null | undefined): Tone =>
  mps2 === null || mps2 === undefined
    ? undefined
    : mps2 >= VIBRATION_BAD_MPS2
      ? 'bad'
      : mps2 >= VIBRATION_WARN_MPS2
        ? 'warn'
        : 'ok'
const vibrationRows = computed<Row[]>(() => {
  const v = tm.value?.vibration ?? null
  const axis = (key: 'x' | 'y' | 'z', mps2: number | null | undefined): Row => ({
    label: t(`setup.sensors.axis.${key}`),
    value: withUnit(fixed(mps2, 1), t('units.mps2')),
    tone: vibrationTone(mps2),
  })
  return [
    axis('x', v?.x_mps2),
    axis('y', v?.y_mps2),
    axis('z', v?.z_mps2),
    ...[0, 1, 2].map((i): Row => ({
      label: t('setup.sensors.clipping', { n: i + 1 }),
      value: v?.clipping[i]?.toString() ?? UNKNOWN,
      tone: v && (v.clipping[i] ?? 0) > 0 ? 'warn' : undefined,
    })),
  ]
})

const powerRows = computed<Row[]>(() => {
  const p = tm.value?.power ?? null
  return [
    { label: t('setup.sensors.board'), value: withUnit(fixed(p?.board_v, 2), t('units.v')) },
    { label: t('setup.sensors.servo'), value: withUnit(fixed(p?.servo_v, 2), t('units.v')) },
  ]
})

const stale = computed(() => ({
  health: isStale(health.value?.age_ms, PERIOD_MS.health),
  gps: isStale(tm.value?.gps?.age_ms, PERIOD_MS.gps),
  ekf: isStale(ekf.value?.age_ms, PERIOD_MS.ekf),
  vibration: isStale(tm.value?.vibration?.age_ms, PERIOD_MS.vibration),
  power: isStale(tm.value?.power?.age_ms, PERIOD_MS.power),
}))

interface Group {
  id: 'gps' | 'ekf' | 'vibration' | 'power'
  title: string
  rows: Row[]
  stale: boolean
}
/** Left column GPS + Vibration, right column EKF (with its flags) + Power: about equal heights. */
const columns = computed<Group[][]>(() => [
  [
    { id: 'gps', title: t('setup.sensors.gps'), rows: gpsRows.value, stale: stale.value.gps },
    {
      id: 'vibration',
      title: t('setup.sensors.vibration'),
      rows: vibrationRows.value,
      stale: stale.value.vibration,
    },
  ],
  [
    { id: 'ekf', title: t('setup.sensors.ekf'), rows: ekfRows.value, stale: stale.value.ekf },
    { id: 'power', title: t('setup.sensors.power'), rows: powerRows.value, stale: stale.value.power },
  ],
])
</script>

<template>
  <SettingsCard v-if="!vehicle" :title="t('setup.sensors.health')" data-testid="sensors-page">
    <StateView :title="t('setup.noVehicleTitle')" :description="t('setup.sensors.noVehicle')" />
  </SettingsCard>

  <div v-else class="flex flex-col gap-5" data-testid="sensors-page">
    <SettingsCard :title="t('setup.sensors.health')" data-testid="sensor-health">
      <template #actions>
        <span class="text-caption text-fg-muted tabular-nums">
          <span v-if="stale.health" class="mr-3 text-warn">{{ t('setup.stale') }}</span>
          {{ t('setup.sensors.load', { pct: fixed(health?.load_pct, 1) }) }}
        </span>
      </template>
      <ul
        v-if="sensors.length > 0"
        class="m-0 grid list-none grid-cols-2 gap-x-8 p-0 xl:grid-cols-3"
        :class="stale.health ? 'opacity-60' : ''"
      >
        <li
          v-for="s in sensors"
          :key="s.name"
          class="flex min-h-9 items-center justify-between gap-3 border-b border-line text-body-sm"
          :data-sensor="s.name"
        >
          <span class="min-w-0 truncate" :title="s.name">{{ sensorName(s.name) }}</span>
          <span class="flex shrink-0 items-center gap-1.5" :class="toneClass(s.state.tone)">
            <span class="size-2 rounded-full" :class="dotClass(s.state.tone)" aria-hidden="true" />
            {{ s.state.label }}
          </span>
        </li>
      </ul>
      <p v-else class="m-0 text-body-sm text-fg-muted">
        {{ health ? t('setup.sensors.none') : t('setup.waiting') }}
      </p>
    </SettingsCard>

    <div class="grid grid-cols-2 gap-5">
      <div v-for="(column, c) in columns" :key="c" class="flex flex-col gap-5">
        <!-- The last card of each column stretches, so both columns end on one line. -->
        <SettingsCard
          v-for="g in column"
          :key="g.id"
          :title="g.title"
          class="last:flex-1"
          :data-testid="`sensors-${g.id}`"
        >
          <template v-if="g.stale" #actions>
            <span class="text-caption text-warn">{{ t('setup.stale') }}</span>
          </template>
          <dl class="m-0 flex flex-col" :class="g.stale ? 'opacity-60' : ''">
            <div
              v-for="row in g.rows"
              :key="row.label"
              class="flex min-h-9 items-center justify-between gap-4 border-b border-line text-body-sm last:border-0"
            >
              <dt class="text-fg-muted">{{ row.label }}</dt>
              <dd class="m-0 font-medium tabular-nums" :class="toneClass(row.tone)">{{ row.value }}</dd>
            </div>
          </dl>
          <template v-if="g.id === 'ekf'">
            <p class="m-0 text-caption text-fg-muted">{{ t('setup.sensors.varianceHint') }}</p>
            <ul
              v-if="ekfFlags.length > 0"
              class="m-0 flex list-none flex-wrap gap-1.5 p-0"
              :aria-label="t('setup.sensors.flags')"
              :class="g.stale ? 'opacity-60' : ''"
            >
              <li
                v-for="f in ekfFlags"
                :key="f.key"
                class="inline-flex min-h-7 items-center gap-1.5 rounded-pill px-2.5 text-caption"
                :class="f.bad ? 'bg-warn-soft text-warn' : 'bg-surface-2 text-fg-muted'"
                :data-flag="f.key"
                :data-set="f.set"
              >
                <span
                  class="size-1.5 rounded-full"
                  :class="f.set ? 'bg-current' : 'border border-current'"
                  aria-hidden="true"
                />
                {{ f.label }}
              </li>
            </ul>
          </template>
        </SettingsCard>
      </div>
    </div>
  </div>
</template>
