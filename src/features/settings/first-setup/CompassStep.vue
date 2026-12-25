<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import CalibrationLeaveGuard from '../sensors/CalibrationLeaveGuard.vue'
import CompassCalibrationCard from '../sensors/CompassCalibrationCard.vue'
import { useCalibration } from '../sensors/useCalibration'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { usePageStreams } from '../shared/usePageStreams'
import SetupStep from './SetupStep.vue'

/** Step 8: compass calibration outdoors, and whether the GPS has a fix; either may not be fitted. */
const { t } = useI18n()
usePageStreams('sensors')
usePageStreams('calibration')
const { compass } = useCalibration()
const { param, telemetry } = useSetupVehicle()
const unfinished = computed(() => {
  const stage = compass.value?.stage
  return stage === 'running' ? 'compass' : stage === 'review' ? 'review' : null
})
const enabled = computed(() => param('COMPASS_ENABLE') !== 0)
const satellites = computed(() => telemetry.value?.gps?.satellites ?? '—')
</script>

<template>
  <SetupStep step="compass">
    <WarningNote v-if="enabled" :title="t('firstSetup.compass.outdoorsTitle')">
      {{ t('firstSetup.compass.outdoors') }}
    </WarningNote>
    <CompassCalibrationCard v-if="enabled" />
    <SettingsCard
      :title="t('firstSetup.compass.fitted')"
      :description="t('firstSetup.compass.fittedDescription')"
    >
      <template #actions>
        <span class="text-body-sm text-fg-muted tabular-nums">{{
          t('firstSetup.compass.satellites', { count: satellites })
        }}</span>
      </template>
      <div class="flex flex-col">
        <ParamField name="COMPASS_ENABLE" />
        <ParamField name="EK3_SRC1_YAW" />
        <ParamField name="GPS1_TYPE" />
      </div>
      <p class="m-0 text-body-sm text-fg-muted">{{ t('firstSetup.compass.can') }}</p>
    </SettingsCard>
  </SetupStep>
  <CalibrationLeaveGuard :of="unfinished" />
</template>
