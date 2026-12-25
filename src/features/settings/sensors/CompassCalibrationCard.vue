<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, ConfirmDialog } from '@/ui'
import type { CompassCalStatus } from '@/services/gcsApi'
import SettingsCard from '../shared/SettingsCard.vue'
import { useParamValue } from '../shared/useParamValue'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useVehicleReboot } from '../shared/useVehicleReboot'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import CalibrationBar from './CalibrationBar.vue'
import { COMPASS_PARAMS, fixed } from './sensorView'
import { useCalibration } from './useCalibration'

/**
 * Compass calibration (ADR 0012): the pilot turns the vehicle until every
 * compass has seen all directions, then compares the new offsets with the
 * stored ones. Nothing is stored before Save. Even a stopped calibration
 * keeps ArduPilot from arming until a reboot, unless every arming check is
 * off: then only its mandatory checks run, without the compass ones
 * (`AP_Arming_Copter::run_pre_arm_checks`).
 */
const { t } = useI18n()
const { param, telemetry } = useSetupVehicle({ withParams: true })
const { compass, compassRunning, compassSilent, offline, blocked, pending, send } = useCalibration()
const { canReboot, rebooting, dialogDescription, reboot } = useVehicleReboot()
/** For the names of the orientations. */
const orient = useParamValue('COMPASS_ORIENT')
const orientName = (value: number) =>
  orient.options.value.find((o) => o.value === value)?.label ?? String(value)

const stage = computed(() => compass.value?.stage ?? null)
const title = computed(() => t('sensors.calibration.compass.title'))
const rebootNote = computed(() => {
  const prearm = telemetry.value?.health?.prearm ?? null
  const says = prearm === null ? 'unknown' : prearm === 'checks_disabled' ? 'notRefused' : 'refused'
  return t(`sensors.calibration.compass.reboot.${says}`)
})

const offsets = (v: readonly (number | null)[]) => v.map((x) => fixed(x, 0)).join(' / ')
const stored = (i: number) =>
  offsets(['X', 'Y', 'Z'].map((axis) => param(`COMPASS_OFS${i === 0 ? '' : i + 1}_${axis}`)))
/** ArduPilot turns an external compass by itself from `COMPASS_AUTO_ROT` 2 on. */
const AUTO_ROT_FIX = 2
function orientation(status: CompassCalStatus | null): { text: string; warn: boolean } {
  const r = status?.result
  if (!r) return { text: '—', warn: false }
  if (r.new_orientation === r.old_orientation) return { text: orientName(r.old_orientation), warn: false }
  const external = (param(COMPASS_PARAMS.external[status.index] ?? '') ?? 0) !== 0
  const turned = external && (param('COMPASS_AUTO_ROT') ?? 0) >= AUTO_ROT_FIX
  const names = { from: orientName(r.old_orientation), to: orientName(r.new_orientation) }
  return turned
    ? { text: t('sensors.calibration.compass.turned', names), warn: false }
    : { text: t('sensors.calibration.compass.looksLike', names), warn: true }
}

const rows = computed(() =>
  COMPASS_PARAMS.devId.flatMap((name, index) => {
    const status = compass.value?.compasses.find((c) => c.index === index) ?? null
    if (!status && (param(name) ?? 0) === 0) return []
    const state = status?.state ?? null
    const pct = state === 'succeeded' ? 100 : (status?.completion_pct ?? 0)
    return [
      {
        index,
        pct,
        pctText: state ? `${pct} %` : '',
        state,
        tone:
          state === 'succeeded'
            ? 'text-ok'
            : state === null || state === 'waiting' || state === 'running'
              ? 'text-fg-muted'
              : 'text-bad',
        fit: fixed(status?.result?.fitness_mgauss, 1),
        stored: stored(index),
        found: status?.result ? offsets(status.result.offsets_mgauss) : '—',
        orientation: orientation(status),
      },
    ]
  }),
)
const someFailed = computed(
  () => compass.value?.compasses.some((c) => !['waiting', 'running', 'succeeded'].includes(c.state)) ?? false,
)

const bar = computed<{ text: string; tone: 'muted' | 'accent' | 'ok' | 'warn' | 'bad' }>(() => {
  const s = stage.value
  if (s === 'running' || s === 'review') {
    if (offline.value) return { text: offline.value, tone: 'warn' }
    if (compassSilent.value)
      return {
        text: t(s === 'running' ? 'sensors.calibration.silent' : 'sensors.calibration.compass.reviewSilent'),
        tone: 'warn',
      }
    if (s === 'running') return { text: t('sensors.calibration.compass.running'), tone: 'accent' }
    return someFailed.value
      ? { text: t('sensors.calibration.compass.reviewSome'), tone: 'warn' }
      : { text: t('sensors.calibration.compass.review'), tone: 'accent' }
  }
  if (s === 'saved') return { text: t('sensors.calibration.compass.saved'), tone: 'ok' }
  if (s === 'failed')
    return { text: t('sensors.calibration.compass.failed', { reboot: rebootNote.value }), tone: 'bad' }
  if (s === 'cancelled')
    return { text: t('sensors.calibration.compass.cancelled', { reboot: rebootNote.value }), tone: 'warn' }
  return { text: blocked.value ?? t('sensors.calibration.compass.idle'), tone: 'muted' }
})

const start = () => send({ kind: 'start_compass_calibration' }, title.value)
const save = () => send({ kind: 'save_compass_calibration' }, t('sensors.calibration.compass.save'))
const cancel = () => send({ kind: 'cancel_compass_calibration' }, t('sensors.calibration.stop'))
const restarting = useVehicleDialog()
</script>

<template>
  <SettingsCard
    :title="title"
    :description="t('sensors.calibration.compass.description')"
    data-testid="compass-calibration"
  >
    <div class="overflow-x-auto">
      <table class="w-full border-collapse text-body-sm">
        <thead class="text-left text-caption text-fg-muted">
          <tr class="border-b border-line">
            <th class="py-2 pr-4 font-medium">{{ t('sensors.compass.col.compass') }}</th>
            <th class="w-52 py-2 pr-4 font-medium">{{ t('sensors.calibration.compass.col.progress') }}</th>
            <th class="py-2 pr-4 text-right font-medium">{{ t('sensors.calibration.compass.col.fit') }}</th>
            <th class="py-2 pr-4 text-right font-medium">
              {{ t('sensors.calibration.compass.col.stored') }}
            </th>
            <th class="py-2 pr-4 text-right font-medium">{{ t('sensors.calibration.compass.col.found') }}</th>
            <th class="py-2 font-medium">{{ t('sensors.compass.col.orientation') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="rows.length === 0" class="h-hit text-fg-muted">
            <td colspan="6">{{ t('sensors.calibration.compass.none') }}</td>
          </tr>
          <tr
            v-for="row in rows"
            :key="row.index"
            class="h-14 border-b border-line last:border-0"
            :data-testid="`magcal-row-${row.index}`"
          >
            <td class="pr-4 font-medium whitespace-nowrap">
              {{ t('sensors.compass.name', { n: row.index + 1 }) }}
            </td>
            <td class="pr-4">
              <div class="flex flex-col gap-1.5">
                <span class="flex justify-between gap-2 text-caption" :class="row.tone">
                  <span class="truncate">{{
                    t(`sensors.calibration.compass.state.${row.state ?? 'idle'}`)
                  }}</span>
                  <span class="tabular-nums">{{ row.pctText }}</span>
                </span>
                <span class="h-1.5 w-full overflow-hidden rounded-full bg-surface-3" aria-hidden="true">
                  <span class="block h-full rounded-full bg-accent" :style="{ width: `${row.pct}%` }" />
                </span>
              </div>
            </td>
            <td class="pr-4 text-right tabular-nums">{{ row.fit }}</td>
            <td class="pr-4 text-right whitespace-nowrap tabular-nums">{{ row.stored }}</td>
            <td class="pr-4 text-right font-medium whitespace-nowrap tabular-nums">{{ row.found }}</td>
            <td :class="row.orientation.warn && 'text-warn'">{{ row.orientation.text }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <CalibrationBar :text="bar.text" :tone="bar.tone">
      <template v-if="compassRunning">
        <AppButton
          :disabled="offline !== null"
          :loading="pending('cancel_compass_calibration')"
          data-testid="compass-stop"
          @click="cancel"
        >
          {{ t('sensors.calibration.stop') }}
        </AppButton>
        <AppButton
          v-if="compassSilent"
          variant="primary"
          :disabled="blocked !== null || pending('cancel_compass_calibration')"
          :loading="pending('start_compass_calibration')"
          data-testid="compass-start"
          @click="start"
        >
          {{ t('sensors.calibration.again') }}
        </AppButton>
      </template>
      <template v-else-if="stage === 'review'">
        <AppButton
          variant="ghost"
          :disabled="offline !== null || pending('save_compass_calibration')"
          :loading="pending('cancel_compass_calibration')"
          data-testid="compass-discard"
          @click="cancel"
        >
          {{ t('sensors.calibration.compass.discard') }}
        </AppButton>
        <AppButton
          v-if="compassSilent"
          variant="primary"
          :disabled="blocked !== null || pending('cancel_compass_calibration')"
          :loading="pending('start_compass_calibration')"
          data-testid="compass-start"
          @click="start"
        >
          {{ t('sensors.calibration.again') }}
        </AppButton>
        <AppButton
          v-else
          variant="primary"
          :disabled="offline !== null || pending('cancel_compass_calibration')"
          :loading="pending('save_compass_calibration')"
          data-testid="compass-save"
          @click="save"
        >
          {{ t('sensors.calibration.compass.save') }}
        </AppButton>
      </template>
      <template v-else>
        <AppButton
          v-if="stage"
          :variant="stage === 'saved' ? 'primary' : undefined"
          :disabled="!canReboot"
          :loading="rebooting"
          data-testid="compass-reboot"
          @click="restarting = true"
        >
          {{ t('flight.action.reboot') }}
        </AppButton>
        <AppButton
          :variant="stage === 'saved' ? 'ghost' : 'primary'"
          :disabled="blocked !== null || rows.length === 0"
          :loading="pending('start_compass_calibration')"
          data-testid="compass-start"
          @click="start"
        >
          {{ stage ? t('sensors.calibration.again') : t('sensors.calibration.start') }}
        </AppButton>
      </template>
    </CalibrationBar>
    <ConfirmDialog
      v-model:open="restarting"
      :title="t('flight.rebootDialog.title')"
      :description="dialogDescription"
      :confirm-label="t('flight.action.reboot')"
      @confirm="reboot()"
    />
  </SettingsCard>
</template>
