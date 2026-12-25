<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { modeParams, modeSwitchPosition, modeSwitchRange } from '../setup/setupStatus'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { RC_PERIOD_MS, validPulse } from './rcCalibration'

/**
 * The flight-mode switch: its channel (`FLTMODE_CH`, Rover `MODE_CH`) and the
 * mode of each of the six positions, with the PWM band ArduPilot decodes for
 * it (`RC_Channel::read_6pos_switch`). The position the live pulse selects is
 * marked beside its field; it follows the channel the vehicle uses now, not a
 * draft, and is not shown on stale input.
 */
const { t } = useI18n()
const { vehicle, telemetry, isStale, param } = useSetupVehicle()

const names = computed(() => modeParams(vehicle.value?.class))
const rc = computed(() => telemetry.value?.rc ?? null)
const stale = computed(() => isStale(rc.value?.age_ms, RC_PERIOD_MS))
/** Repeated by the vehicle, perhaps from before the radio was lost. */
const maybeOld = computed(() => rc.value?.maybe_old ?? false)
const channel = computed(() => (names.value ? param(names.value.channel) : null))
const pwm = computed(() => {
  const ch = channel.value
  const us = ch !== null && ch >= 1 ? rc.value?.channels_us[ch - 1] : undefined
  return validPulse(us) ? us : null
})
const position = computed(() => (stale.value ? null : modeSwitchPosition(pwm.value)))

function band(index: number): string {
  const [from, to] = modeSwitchRange(index)
  if (from === null) return t('setup.modes.range.low', { to })
  if (to === null) return t('setup.modes.range.high', { from })
  return t('setup.modes.range.mid', { from, to })
}
</script>

<template>
  <SettingsCard :title="t('fc.rc.modes')" :description="t('fc.rc.modesHint')" data-testid="rc-modes">
    <template #actions>
      <span class="text-caption text-warn" :class="stale || maybeOld ? '' : 'invisible'">{{
        maybeOld && !stale ? t('fc.rc.maybeOld') : t('setup.stale')
      }}</span>
    </template>
    <p v-if="!names" class="m-0 text-body-sm text-fg-muted">{{ t('setup.modes.notSupported') }}</p>
    <div v-else class="@container flex flex-col gap-2">
      <!--
        The channel the switch is on, set apart since every position depends on it.
        It lines up with the left column of positions; the grey band runs from just
        before the name to just past the field, not under the Write column (6.5rem
        in ParamFieldRow).
      -->
      <div class="grid items-center gap-x-5 @2xl:grid-cols-2">
        <div class="relative isolate" data-testid="modes-channel">
          <span
            class="absolute inset-y-0 -left-3 right-[6.5rem] -z-10 rounded-md bg-surface-2"
            aria-hidden="true"
          />
          <ParamField
            :name="names.channel"
            :label="t('setup.modes.channelLabel')"
            :hint="t('setup.modes.channelHint')"
          />
        </div>
        <p v-if="channel !== null && channel < 1" class="m-0 text-body-sm text-warn">
          {{ t('setup.modes.noChannel', { param: names.channel }) }}
        </p>
      </div>
      <hr class="m-0 border-0 border-t border-line" />
      <!-- Positions 1–3 beside 4–6 in a wide card; each pair shares a row. -->
      <div
        class="grid gap-x-5 @2xl:grid-flow-col @2xl:grid-cols-2 @2xl:grid-rows-[repeat(3,auto)] @2xl:*:nth-[3n]:border-b-0"
      >
        <ParamField
          v-for="(slot, i) in names.slots"
          :key="slot"
          :name="slot"
          :label="t('setup.modes.slot', { n: i + 1 })"
          :hint="band(i)"
          :active="position === i"
          :active-label="t('setup.modes.here')"
        />
      </div>
    </div>
  </SettingsCard>
</template>
