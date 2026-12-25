<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SensorGate from './SensorGate.vue'
import StatTile from './StatTile.vue'
import { SENSOR_TONE, sensorState } from './sensorView'

/**
 * Sensors › External Vision: the visual odometry camera (`VISO_*`).
 * ArduPilot sends nothing back about what it receives, so the only live
 * value is its health bit in `SYS_STATUS`.
 */
const { t } = useI18n()
const { vehicle, telemetry } = useSetupVehicle()
const state = computed(() => sensorState(telemetry.value?.health ?? null, 'VISION_POSITION'))
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="vision-page">
      <SensorGate type="VISO_TYPE" detail="VISO_DELAY_MS">
        <StatTile
          :class="vehicle?.stale && 'opacity-55'"
          :label="t('sensors.vision.state')"
          :value="t(`sensors.state.${state}`)"
          :tone="SENSOR_TONE[state]"
          :note="t('sensors.vision.stateHint')"
          data-testid="vision-state"
        />
        <div class="grid items-start gap-5 2xl:grid-cols-2">
          <SettingsCard :title="t('sensors.vision.camera')" :description="t('sensors.vision.cameraHint')">
            <div class="flex flex-col">
              <ParamField name="VISO_ORIENT" />
              <ParamField name="VISO_POS_X" />
              <ParamField name="VISO_POS_Y" />
              <ParamField name="VISO_POS_Z" />
              <ParamField name="VISO_SCALE" />
              <ParamField name="VISO_DELAY_MS" />
            </div>
          </SettingsCard>
          <SettingsCard :title="t('sensors.vision.trust')" :description="t('sensors.vision.trustHint')">
            <div class="flex flex-col">
              <ParamField name="VISO_POS_M_NSE" />
              <ParamField name="VISO_VEL_M_NSE" />
              <ParamField name="VISO_YAW_M_NSE" />
              <ParamField name="VISO_QUAL_MIN" />
            </div>
          </SettingsCard>
        </div>
      </SensorGate>
    </div>
  </ParamsReady>
</template>
