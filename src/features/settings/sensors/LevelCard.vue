<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, ConfirmDialog } from '@/ui'
import SettingsCard from '../shared/SettingsCard.vue'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import CalibrationBar from './CalibrationBar.vue'
import { useCalibration } from './useCalibration'

/**
 * Level calibration (ADR 0012): the vehicle takes its attitude now as level
 * and stores it at once (`AHRS_TRIM_X/Y`), so it asks first and shows the
 * angles before and after.
 */
const { t } = useI18n()
const { vehicle, param } = useSetupVehicle({ withParams: true })
const { blocked, pending, send } = useCalibration()

const RAD_TO_DEG = 180 / Math.PI
const AXES = [
  { key: 'roll', name: 'AHRS_TRIM_X' },
  { key: 'pitch', name: 'AHRS_TRIM_Y' },
] as const
const values = () => AXES.map((a) => param(a.name))
/** The angles before the last calibration on this page. */
const before = ref<(number | null)[] | null>(null)
watch(
  () => vehicle.value?.system_id,
  () => (before.value = null),
)
const degrees = (rad: number | null | undefined) =>
  rad === null || rad === undefined ? '—' : `${(rad * RAD_TO_DEG).toFixed(2)}°`
const rows = computed(() =>
  AXES.map((a, i) => ({
    key: a.key,
    now: degrees(param(a.name)),
    was: before.value ? t('sensors.calibration.level.was', { v: degrees(before.value[i]) }) : '',
  })),
)

const dialog = useVehicleDialog()
const running = computed(() => pending('calibrate_level'))
async function level() {
  // Asked again: the vehicle may have armed while the dialog was open.
  if (blocked.value !== null) return
  const old = values()
  if (await send({ kind: 'calibrate_level' }, t('sensors.calibration.level.title'))) before.value = old
}
const text = computed(() => {
  if (running.value) return t('sensors.calibration.level.running')
  if (blocked.value) return blocked.value
  return before.value ? t('sensors.calibration.level.stored') : t('sensors.calibration.level.idle')
})
</script>

<template>
  <SettingsCard
    :title="t('sensors.calibration.level.title')"
    :description="t('sensors.calibration.level.description')"
    data-testid="level-calibration"
  >
    <dl class="m-0 flex flex-1 flex-col">
      <div
        v-for="row in rows"
        :key="row.key"
        class="flex min-h-hit items-center justify-between gap-4 border-b border-line py-1.5 text-body-sm last:border-0"
      >
        <dt class="text-fg-muted">{{ t(`sensors.calibration.level.${row.key}`) }}</dt>
        <dd class="m-0 flex items-baseline gap-3 tabular-nums" :data-testid="`level-${row.key}`">
          <span class="text-fg-subtle">{{ row.was }}</span>
          <span class="font-medium">{{ row.now }}</span>
        </dd>
      </div>
    </dl>
    <CalibrationBar :text="text" :tone="running ? 'accent' : before && !blocked ? 'ok' : 'muted'">
      <AppButton
        :disabled="blocked !== null"
        :loading="running"
        data-testid="level-start"
        @click="dialog = true"
      >
        {{ t('sensors.calibration.level.start') }}
      </AppButton>
    </CalibrationBar>
    <ConfirmDialog
      v-model:open="dialog"
      :title="t('sensors.calibration.level.dialogTitle')"
      :description="t('sensors.calibration.level.dialogHint')"
      :confirm-label="t('sensors.calibration.level.start')"
      @confirm="level"
    />
  </SettingsCard>
</template>
