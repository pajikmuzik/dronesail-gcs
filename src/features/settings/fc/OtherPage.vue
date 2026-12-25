<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { failsafeAction, type FailsafeParam } from './failsafeEffect'

/**
 * Flight Controller › Other: battery monitor, battery failsafe, return to
 * launch and the radio / ground-station failsafes. Every action field says
 * in one line what the chosen action does, and a threshold of 0 says that it
 * turns the check off (ArduPilot: "0 disables"). Writes as everywhere else.
 */
const { t } = useI18n()

const action = (param: FailsafeParam) => (value: number) => {
  const a = failsafeAction(param, value)
  return a ? t(`fc.other.effect.${a}`) : null
}
const zeroOff = (value: number) => (value === 0 ? t('fc.other.zeroOff') : null)
const rtlAlt = (value: number) => (value === 0 ? t('fc.other.rtlAltZero') : null)
const rtlFinal = (value: number) => (value === 0 ? t('fc.other.rtlFinalZero') : null)
const crash = (value: number) =>
  value === 0 ? t('fc.other.crashOff') : value === 1 ? t('fc.other.crashOn') : null
</script>

<template>
  <ParamsReady>
    <div class="grid gap-5 2xl:grid-cols-2" data-testid="other-page">
      <SettingsCard :title="t('fc.other.battery')" :description="t('fc.other.batteryHint')">
        <div class="flex flex-col">
          <ParamField name="BATT_MONITOR" />
          <ParamField name="BATT_CAPACITY" />
          <ParamField name="BATT_VOLT_MULT" />
          <ParamField name="BATT_AMP_PERVLT" />
        </div>
      </SettingsCard>

      <SettingsCard :title="t('fc.other.batteryFs')" :description="t('fc.other.batteryFsHint')">
        <div class="flex flex-col">
          <ParamField name="BATT_LOW_VOLT" :explain="zeroOff" />
          <ParamField name="BATT_LOW_MAH" :explain="zeroOff" />
          <ParamField name="BATT_FS_LOW_ACT" :explain="action('battery')" />
          <ParamField name="BATT_CRT_VOLT" :explain="zeroOff" />
          <ParamField name="BATT_CRT_MAH" :explain="zeroOff" />
          <ParamField name="BATT_FS_CRT_ACT" :explain="action('battery')" />
        </div>
      </SettingsCard>

      <SettingsCard :title="t('fc.other.rtl')" :description="t('fc.other.rtlHint')">
        <div class="flex flex-col">
          <ParamField name="RTL_ALT_M" :explain="rtlAlt" />
          <ParamField name="RTL_ALT_FINAL_M" :explain="rtlFinal" />
          <ParamField name="RTL_ALT_TYPE" />
          <ParamField name="RTL_LOIT_TIME" />
          <ParamField name="RTL_SPEED_MS" />
        </div>
      </SettingsCard>

      <SettingsCard :title="t('fc.other.rcFs')" :description="t('fc.other.rcFsHint')">
        <div class="flex flex-col">
          <ParamField name="FS_THR_ENABLE" :explain="action('radio')" />
          <ParamField name="FS_THR_VALUE" />
          <ParamField name="FS_GCS_ENABLE" :explain="action('gcs')" />
          <ParamField name="FS_OPTIONS" />
          <ParamField name="FS_CRASH_CHECK" :explain="crash" />
        </div>
      </SettingsCard>
    </div>
  </ParamsReady>
</template>
