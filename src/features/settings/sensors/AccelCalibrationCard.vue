<script setup lang="ts">
import { computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Check } from '@lucide/vue'
import { AppButton, ConfirmDialog } from '@/ui'
import SettingsCard from '../shared/SettingsCard.vue'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useVehicleReboot } from '../shared/useVehicleReboot'
import CalibrationBar from './CalibrationBar.vue'
import PoseDiagram from './PoseDiagram.vue'
import { POSES, useCalibration } from './useCalibration'

/**
 * The six-position accelerometer calibration (ADR 0012). The vehicle leads:
 * it names the pose, the pilot confirms it lies that way. ArduPilot has no
 * command to stop it, so Stop reboots the flight controller, which brings
 * back the stored calibration.
 */
const { t } = useI18n()
const { accel, accelRunning, accelSilent, offline, blocked, pending, send } = useCalibration()
const { canReboot, rebooting, dialogDescription, reboot } = useVehicleReboot()

const stage = computed(() => accel.value?.stage ?? null)
const pose = computed(() => (accelRunning.value ? (accel.value?.pose ?? null) : null))
const current = computed(() => (pose.value ? POSES.indexOf(pose.value) : -1))
const done = (index: number) => stage.value === 'succeeded' || index < current.value

const title = computed(() => t('sensors.calibration.accel.title'))
const bar = computed<{ text: string; tone: 'muted' | 'accent' | 'ok' | 'warn' | 'bad' }>(() => {
  if (accelRunning.value) {
    if (offline.value) return { text: offline.value, tone: 'warn' }
    if (accelSilent.value) return { text: t('sensors.calibration.silent'), tone: 'warn' }
    if (stage.value === 'waiting' && pose.value)
      return { text: t(`sensors.calibration.accel.do.${pose.value}`), tone: 'accent' }
    return {
      text: t(`sensors.calibration.accel.${stage.value === 'sampling' ? 'sampling' : 'starting'}`),
      tone: 'accent',
    }
  }
  if (stage.value === 'succeeded') return { text: t('sensors.calibration.accel.succeeded'), tone: 'ok' }
  if (stage.value === 'failed') return { text: t('sensors.calibration.accel.failed'), tone: 'bad' }
  if (blocked.value) return { text: blocked.value, tone: 'muted' }
  if (stage.value === 'cancelled') return { text: t('sensors.calibration.accel.cancelled'), tone: 'warn' }
  return { text: t('sensors.calibration.accel.idle'), tone: 'muted' }
})

const start = () => send({ kind: 'start_accel_calibration' }, title.value)
function confirm() {
  if (pose.value) void send({ kind: 'confirm_accel_pose', pose: pose.value }, title.value)
}
const stopping = useVehicleDialog()
const restarting = useVehicleDialog()
// It ended while the dialog was open: "nothing was stored" may be wrong now.
watch(accelRunning, (running) => {
  if (!running) stopping.value = false
})
</script>

<template>
  <SettingsCard
    :title="title"
    :description="t('sensors.calibration.accel.description')"
    data-testid="accel-calibration"
  >
    <ol class="m-0 grid list-none grid-cols-6 gap-2 p-0">
      <li
        v-for="(p, i) in POSES"
        :key="p"
        class="flex min-w-0 flex-col items-center gap-2 rounded-sm border-2 px-1 pt-2 pb-3 text-center"
        :class="
          i === current
            ? 'border-accent bg-accent-soft text-fg'
            : 'border-transparent bg-surface-2 text-fg-muted'
        "
        :aria-current="i === current ? 'step' : undefined"
        :data-testid="`pose-${p}`"
      >
        <PoseDiagram :pose="p" />
        <span class="flex items-center gap-1 text-caption leading-tight font-medium">
          <Check
            v-if="done(i)"
            class="size-3.5 shrink-0 text-ok"
            :aria-label="t('sensors.calibration.accel.done')"
          />
          {{ t(`sensors.calibration.accel.pose.${p}`) }}
        </span>
      </li>
    </ol>
    <CalibrationBar :text="bar.text" :tone="bar.tone">
      <template v-if="accelRunning">
        <AppButton
          variant="ghost"
          :disabled="!canReboot"
          :loading="rebooting"
          data-testid="accel-stop"
          @click="stopping = true"
        >
          {{ t('sensors.calibration.stop') }}
        </AppButton>
        <AppButton
          v-if="accelSilent"
          variant="primary"
          :disabled="blocked !== null"
          :loading="pending('start_accel_calibration')"
          data-testid="accel-start"
          @click="start"
        >
          {{ t('sensors.calibration.again') }}
        </AppButton>
        <AppButton
          v-else
          variant="primary"
          :disabled="stage !== 'waiting' || offline !== null"
          :loading="pending('confirm_accel_pose')"
          data-testid="accel-confirm"
          @click="confirm"
        >
          {{ t('sensors.calibration.accel.inPosition') }}
        </AppButton>
      </template>
      <template v-else>
        <AppButton
          v-if="stage === 'succeeded' || stage === 'failed'"
          :disabled="!canReboot"
          :loading="rebooting"
          :variant="stage === 'succeeded' ? 'primary' : undefined"
          data-testid="accel-reboot"
          @click="restarting = true"
        >
          {{ t('flight.action.reboot') }}
        </AppButton>
        <AppButton
          :variant="stage === 'succeeded' ? 'ghost' : 'primary'"
          :disabled="blocked !== null"
          :loading="pending('start_accel_calibration')"
          data-testid="accel-start"
          @click="start"
        >
          {{ stage ? t('sensors.calibration.again') : t('sensors.calibration.start') }}
        </AppButton>
      </template>
    </CalibrationBar>
    <ConfirmDialog
      v-model:open="stopping"
      :title="t('sensors.calibration.accel.stopTitle')"
      :description="t('sensors.calibration.accel.stopHint')"
      :confirm-label="t('flight.action.reboot')"
      :cancel-label="t('sensors.calibration.accel.goOn')"
      @confirm="reboot()"
    />
    <ConfirmDialog
      v-model:open="restarting"
      :title="t('flight.rebootDialog.title')"
      :description="dialogDescription"
      :confirm-label="t('flight.action.reboot')"
      @confirm="reboot()"
    />
  </SettingsCard>
</template>
