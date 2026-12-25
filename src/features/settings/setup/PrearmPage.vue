<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleX, RefreshCw } from '@lucide/vue'
import { AppButton, StateView, StatusPill } from '@/ui'
import { useArmingReportStore } from '@/stores/armingReport'
import { useFlightStore } from '@/stores/flight'
import { useMessagesStore } from '@/stores/messages'
import SettingsCard from '../shared/SettingsCard.vue'
import { latestPrearmReport } from './setupStatus'
import { useSetupVehicle } from './useSetupVehicle'

/**
 * Pre-arm checklist. The result is ArduPilot's own pre-arm bit in
 * `SYS_STATUS`; the reasons are its latest burst of `PreArm:` texts, which it
 * repeats every 30 s while disarmed. "Check now" asks for them at once
 * (`MAV_CMD_RUN_PREARM_CHECKS`), which never arms.
 */
const { t, te } = useI18n()
const flight = useFlightStore()
const messages = useMessagesStore()
const armingReport = useArmingReportStore()
const { vehicle, telemetry } = useSetupVehicle()

type State =
  'passing' | 'failing' | 'checks_disabled' | 'armed' | 'unknown' | 'waiting' | 'rechecking' | 'link_lost'
const TONE: Record<State, 'ok' | 'bad' | 'warn' | 'neutral'> = {
  passing: 'ok',
  failing: 'bad',
  checks_disabled: 'warn',
  armed: 'neutral',
  unknown: 'neutral',
  waiting: 'neutral',
  rechecking: 'neutral',
  link_lost: 'warn',
}

const health = computed(() => telemetry.value?.health ?? null)
const state = computed<State>(() => {
  const v = vehicle.value
  if (!v || v.stale) return 'link_lost'
  if (v.armed) return 'armed'
  if (!health.value) return 'waiting'
  if (armingReport.passIsOld) return 'rechecking'
  return health.value.prearm ?? 'unknown'
})

const report = computed(() =>
  vehicle.value ? latestPrearmReport(messages.list, vehicle.value.system_id) : null,
)
/** Reasons matter while the checks fail, or when the vehicle gives no result. */
const showReasons = computed(() => ['failing', 'unknown', 'link_lost'].includes(state.value))
const unhealthy = computed(() => health.value?.unhealthy ?? [])

const sensorName = (name: string) =>
  te(`setup.sensors.names.${name}`) ? t(`setup.sensors.names.${name}`) : name
const time = (unixMs: number) =>
  new Date(unixMs).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  })

const checking = computed(() => flight.pending.has('run_prearm_checks'))
const canCheck = computed(() => !!vehicle.value && !vehicle.value.stale && !vehicle.value.armed)
const checkTitle = computed(() => {
  if (!vehicle.value) return t('flight.unavailable.no_vehicle')
  if (vehicle.value.stale) return t('flight.unavailable.no_link')
  if (vehicle.value.armed) return t('flight.unavailable.armed')
  return t('setup.prearm.checkNowHint')
})
function checkNow() {
  if (!vehicle.value || !canCheck.value) return
  void flight.run(vehicle.value.system_id, { kind: 'run_prearm_checks' }, t('setup.prearm.checkNow'), {
    quietAccept: true,
  })
}
</script>

<template>
  <SettingsCard
    :title="t('settings.sections.prearm.title')"
    :description="t('settings.sections.prearm.description')"
    data-testid="prearm-page"
  >
    <template #actions>
      <AppButton
        :disabled="!canCheck"
        :loading="checking"
        :title="checkTitle"
        data-testid="prearm-check-now"
        @click="checkNow"
      >
        <template #icon><RefreshCw v-if="!checking" class="size-4" aria-hidden="true" /></template>
        {{ t('setup.prearm.checkNow') }}
      </AppButton>
    </template>

    <StateView
      v-if="!vehicle"
      :title="t('setup.noVehicleTitle')"
      :description="t('setup.prearm.noVehicle')"
    />

    <template v-else>
      <div class="flex items-center gap-4" aria-live="polite">
        <StatusPill
          :label="t(`setup.prearm.state.${state}`)"
          :tone="TONE[state]"
          size="lg"
          class="min-w-56"
          data-testid="prearm-state"
        />
        <p class="m-0 text-body-sm text-fg-muted">{{ t(`setup.prearm.stateDetail.${state}`) }}</p>
      </div>

      <div v-if="showReasons" class="flex flex-col gap-2" data-testid="prearm-reasons">
        <h3 class="m-0 text-body font-semibold">{{ t('setup.prearm.reasons') }}</h3>
        <template v-if="report">
          <ul class="m-0 flex list-none flex-col divide-y divide-line rounded-md border border-line p-0">
            <li
              v-for="reason in report.reasons"
              :key="reason"
              class="flex min-h-hit items-center gap-3 px-3 py-2 text-body-sm"
            >
              <CircleX class="size-4 shrink-0 text-bad" aria-hidden="true" />
              <span class="min-w-0 [overflow-wrap:anywhere]">{{ reason }}</span>
            </li>
          </ul>
          <p class="m-0 text-caption text-fg-muted">
            {{ t('setup.prearm.reportedAt', { time: time(report.atUnixMs) }) }}
          </p>
        </template>
        <p v-else class="m-0 text-body-sm text-fg-muted">{{ t('setup.prearm.noReasons') }}</p>
      </div>

      <div
        v-if="unhealthy.length > 0"
        class="flex flex-col gap-2"
        :class="vehicle?.stale && 'opacity-55'"
        data-testid="prearm-sensors"
      >
        <h3 class="m-0 text-body font-semibold">{{ t('setup.prearm.sensors') }}</h3>
        <ul class="m-0 flex list-none flex-wrap gap-2 p-0">
          <li
            v-for="name in unhealthy"
            :key="name"
            class="inline-flex min-h-8 items-center gap-2 rounded-pill bg-bad-soft px-3 text-label font-medium text-bad"
          >
            <span class="size-2 rounded-full bg-bad" aria-hidden="true" />
            {{ sensorName(name) }}
          </li>
        </ul>
      </div>
    </template>
  </SettingsCard>
</template>
