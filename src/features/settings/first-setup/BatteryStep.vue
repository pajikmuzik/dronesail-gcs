<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import InitialTuneCard from '../fc/InitialTuneCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import SetupStep from './SetupStep.vue'

/** Step 6: the battery monitor, then the starting values for the propeller and battery. */
const { t } = useI18n()
const { telemetry, vehicle } = useSetupVehicle()
const voltage = computed(() => {
  const v = telemetry.value?.battery?.voltage_v
  return v === null || v === undefined ? '—' : `${v.toFixed(2)} V`
})
const zeroOff = (value: number) => (value === 0 ? t('fc.other.zeroOff') : null)
</script>

<template>
  <SetupStep step="battery">
    <SettingsCard :title="t('fc.other.battery')" :description="t('firstSetup.battery.description')">
      <template #actions>
        <span
          class="text-title-sm font-semibold tabular-nums"
          :class="vehicle?.stale && 'opacity-55'"
          data-testid="first-setup-voltage"
          >{{ voltage }}</span
        >
      </template>
      <div class="flex flex-col">
        <ParamField name="BATT_MONITOR" />
        <ParamField name="BATT_CAPACITY" />
        <ParamField name="BATT_VOLT_MULT" />
        <ParamField name="BATT_AMP_PERVLT" />
      </div>
    </SettingsCard>
    <InitialTuneCard />
    <SettingsCard
      :title="t('firstSetup.battery.limits')"
      :description="t('firstSetup.battery.limitsDescription')"
    >
      <div class="flex flex-col">
        <ParamField name="BATT_LOW_VOLT" :explain="zeroOff" />
        <ParamField name="BATT_CRT_VOLT" :explain="zeroOff" />
        <ParamField name="BATT_ARM_VOLT" :explain="zeroOff" />
      </div>
    </SettingsCard>
  </SetupStep>
</template>
