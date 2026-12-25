<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'

/**
 * What each channel's switch does (`RCn_OPTION`; the field's list filters as
 * the pilot types). Options that arm, disarm or stop the motors say so under
 * the field, because a switch bumped in flight acts at once.
 */
const { t } = useI18n()

/** ArduPilot has `RC1_OPTION` to `RC16_OPTION`. */
const CHANNELS = Array.from({ length: 16 }, (_, i) => i + 1)

/** `RCn_OPTION` codes that act on the motors (4.7.1 `RC_Channel::AUX_FUNC`). */
const MOTOR_OPTIONS: Record<number, 'stop' | 'arm' | 'disarm' | 'interlock'> = {
  31: 'stop', // Motor Emergency Stop
  32: 'interlock', // Motor Interlock
  41: 'arm', // ArmDisarm (4.1 and lower)
  81: 'disarm', // Disarm
  153: 'arm', // ArmDisarm (4.2 and higher)
  154: 'arm', // ArmDisarm with AirMode
  165: 'stop', // Arm/Emergency Motor Stop
}
const warning = (value: number) => {
  const kind = MOTOR_OPTIONS[value]
  return kind ? t(`fc.rc.danger.${kind}`) : null
}
</script>

<template>
  <SettingsCard
    :title="t('fc.rc.functions')"
    :description="t('fc.rc.functionsHint')"
    data-testid="rc-functions"
  >
    <!-- Channels 1–8 beside 9–16 once the card is wide enough; each pair shares a row. -->
    <div class="@container">
      <div
        class="grid gap-x-5 @2xl:grid-flow-col @2xl:grid-cols-2 @2xl:grid-rows-[repeat(8,auto)] @2xl:*:nth-[8n]:border-b-0"
      >
        <ParamField
          v-for="n in CHANNELS"
          :key="n"
          :name="`RC${n}_OPTION`"
          :label="t('setup.radio.channel', { n })"
          :explain="warning"
          explain-tone="warn"
        />
      </div>
    </div>
  </SettingsCard>
</template>
