<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { useParamValue } from '../shared/useParamValue'
import FlightModesCard from './FlightModesCard.vue'
import { RC_PERIOD_MS } from './rcCalibration'
import RcChannelsCard from './RcChannelsCard.vue'
import RcFunctionsCard from './RcFunctionsCard.vue'

/**
 * Flight Controller › RC Input: live channels with calibration, the picked
 * channel's settings beside them, RSSI, the flight-mode switch and each
 * channel's switch function. Every value is written through `ParamField`.
 */
const { t } = useI18n()
const { telemetry, isStale } = useSetupVehicle()

const channel = ref(1)

/** `RSSI_TYPE` (4.7.1): 1 = analog pin, 2 = a PWM value on an RC channel. */
const RssiType = { AnalogPin: 1, RcChannel: 2 } as const
const rssiType = useParamValue('RSSI_TYPE')
const rssi = computed(() => {
  const v = telemetry.value?.rc?.rssi_pct
  return v === null || v === undefined ? '—' : `${v} %`
})
const rssiStale = computed(() => isStale(telemetry.value?.rc?.age_ms, RC_PERIOD_MS))
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="rc-input-page">
      <!-- Both columns end on one line: the bars and the last card take up the slack. -->
      <div class="grid gap-5 xl:grid-cols-[minmax(0,1fr)_28.5rem] 2xl:grid-cols-[minmax(0,1fr)_36rem]">
        <RcChannelsCard v-model:selected="channel" />
        <div class="flex flex-col gap-5">
          <SettingsCard :title="t('setup.radio.channel', { n: channel })" data-testid="rc-channel">
            <div class="flex flex-col">
              <ParamField
                v-for="suffix in ['REVERSED', 'MIN', 'TRIM', 'MAX', 'DZ']"
                :key="`${channel}-${suffix}`"
                :name="`RC${channel}_${suffix}`"
              />
            </div>
          </SettingsCard>
          <SettingsCard class="flex-1" :title="t('fc.rc.rssi')" data-testid="rc-rssi">
            <template #actions>
              <span
                class="text-caption text-warn"
                :class="rssiStale ? '' : 'invisible'"
                data-testid="rc-rssi-stale"
                >{{ t('fc.rc.rssiStale') }}</span
              >
              <span
                class="text-body font-semibold tabular-nums"
                :class="rssiStale && 'opacity-55'"
                data-testid="rc-rssi-value"
                >{{ rssi }}</span
              >
            </template>
            <div class="flex flex-col">
              <ParamField name="RSSI_TYPE" />
              <ParamField v-if="rssiType.shown.value === RssiType.AnalogPin" name="RSSI_ANA_PIN" />
              <template v-if="rssiType.shown.value === RssiType.RcChannel">
                <ParamField name="RSSI_CHANNEL" />
                <ParamField name="RSSI_CHAN_LOW" />
                <ParamField name="RSSI_CHAN_HIGH" />
              </template>
            </div>
          </SettingsCard>
        </div>
      </div>
      <FlightModesCard />
      <RcFunctionsCard />
    </div>
  </ParamsReady>
</template>
