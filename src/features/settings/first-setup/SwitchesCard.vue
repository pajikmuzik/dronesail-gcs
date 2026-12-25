<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import SettingsCard from '../shared/SettingsCard.vue'
import ReviewAndWrite from './ReviewAndWrite.vue'
import SwitchRow from './SwitchRow.vue'
import { ArmOptions, EstopOptions, switchChannels, switchValues } from './switches'
import { useSwitchFinder } from './useSwitchFinder'

/**
 * Picks the channels of the arm switch and the motor emergency stop, by
 * moving the switch or from a list. Nothing is written before the review.
 */
const { t } = useI18n()

const ROLES = ['arm', 'estop'] as const
type Role = (typeof ROLES)[number]

const picked = ref<Record<Role, number | null>>({ arm: null, estop: null })
const pick = (role: Role, channel: number) => (picked.value = { ...picked.value, [role]: channel })
const { vehicle, param, live, channels, positionOf, listening, listen } = useSwitchFinder<Role>({
  onFound: pick,
})
watch(
  () => vehicle.value?.system_id,
  () => (picked.value = { arm: null, estop: null }),
)

const current = (role: Role) => switchChannels(param, role === 'arm' ? ArmOptions : EstopOptions)[0]
/** The channel shown: the new pick, else the vehicle's own. */
const channelOf = (role: Role) => picked.value[role] ?? current(role) ?? null

const wanted = computed(() => {
  const { arm, estop } = picked.value
  // With only one picked, the other keeps its channel, also when both share one.
  return arm === null && estop === null ? null : switchValues({ arm, estop }, param)
})
const combined = computed(() => channelOf('arm') !== null && channelOf('arm') === channelOf('estop'))
</script>

<template>
  <SettingsCard
    :title="t('firstSetup.switches.title')"
    :description="t('firstSetup.switches.description')"
    data-testid="switches-card"
  >
    <ReviewAndWrite :wanted="wanted" testid="switches">
      <div class="flex flex-col">
        <SwitchRow
          v-for="role in ROLES"
          :key="role"
          :label="t(`firstSetup.switches.${role}`)"
          :hint="t(`firstSetup.switches.${combined ? 'combined' : role}Hint`)"
          :channel="channelOf(role)"
          :channels="channels"
          :position="positionOf(channelOf(role))"
          :live="live"
          :listening="listening === role"
          :testid="`switch-${role}`"
          @pick="(n) => pick(role, n)"
          @listen="listen(role)"
        />
      </div>
      <p class="m-0 text-body-sm text-fg-muted">
        {{
          t(
            combined
              ? 'firstSetup.switches.combined'
              : live
                ? 'firstSetup.switches.keepLow'
                : 'firstSetup.switches.noInput',
          )
        }}
      </p>
    </ReviewAndWrite>
  </SettingsCard>
</template>
