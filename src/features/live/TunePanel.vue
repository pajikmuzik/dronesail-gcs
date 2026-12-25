<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { PanelCard, StatusPill } from '@/ui'
import { RC_PERIOD_MS } from '@/features/settings/fc/rcCalibration'
import { neverSaves, switchEffect, switchKind, tuneChannels } from '@/features/settings/first-setup/quicktune'
import { positionOnChannel } from '@/features/settings/first-setup/switches'
import { useSetupVehicle } from '@/features/settings/setup/useSetupVehicle'
import { useTuneStore, type ShownState } from '@/stores/tune'

/**
 * A QuickTune tune while it flies: where the switch is and what that does,
 * and the last thing the script said, with its age. It only shows; the pilot
 * works the switch on the transmitter. The height stays the same in every
 * state, so nothing beside it moves.
 */
const { t } = useI18n()
const store = useTuneStore()
const { vehicle, telemetry, isStale, param, params } = useSetupVehicle()

// Without the drone's own parameters it can't tell which switch it is, nor the gains from before a
// tune. In Live nothing else reads them, for example after a new battery.
watch(
  () => {
    const v = vehicle.value
    const missing = params.current === null || params.outdated
    return store.on && missing && !!v && !v.armed && !v.stale && !v.starting && !params.busy
  },
  (due) => due && params.ensureLoaded(),
  { immediate: true },
)

const channel = computed(() => tuneChannels(param)[0] ?? null)
const position = computed(() => {
  const rc = telemetry.value?.rc
  if (!rc || channel.value === null || isStale(rc.age_ms, RC_PERIOD_MS)) return null
  return positionOnChannel(channel.value, rc.channels_us[channel.value - 1], param)
})
const switchText = computed(() => {
  if (params.current === null) return t('quicktune.panel.unread')
  if (channel.value === null) return t('quicktune.panel.noSwitch')
  if (position.value === null) return t('quicktune.panel.noRadio')
  return t(`quicktune.effect.${switchEffect(switchKind(param), position.value, param)}`)
})

const TONES: Record<ShownState, 'neutral' | 'ok' | 'warn' | 'bad' | 'accent'> = {
  ready: 'neutral',
  notFlying: 'warn',
  tuning: 'accent',
  done: 'warn',
  saved: 'ok',
  reverted: 'neutral',
  aborted: 'bad',
  error: 'bad',
  unconfirmed: 'warn',
}
const tone = computed(() => (store.tune ? TONES[store.tune.state] : 'neutral'))
const label = computed(() => {
  const now = store.tune
  if (now?.axis) return t('quicktune.panel.state.tuningAxis', { axis: t(`quicktune.axis.${now.axis}`) })
  return t(`quicktune.panel.state.${now?.state ?? 'none'}`)
})
const text = computed(() => {
  const state = store.tune?.state ?? 'none'
  if (state !== 'done') return t(`quicktune.panel.text.${state}`)
  if (neverSaves(param)) return t('quicktune.panel.text.doneNever')
  return t(`quicktune.panel.text.${(param('QUIK_AUTO_SAVE') ?? 0) > 0 ? 'doneAuto' : 'done'}`)
})

const SECOND = 1000
const MINUTE_S = 60
const HOUR_S = 3600
const now = ref(Date.now())
let timer: ReturnType<typeof setInterval> | undefined
onMounted(() => (timer = setInterval(() => (now.value = Date.now()), SECOND)))
onBeforeUnmount(() => clearInterval(timer))
const age = computed(() => {
  if (!store.tune) return t('quicktune.panel.noMessage')
  const s = Math.max(0, Math.floor((now.value - store.tune.at) / SECOND))
  if (s < MINUTE_S) return t('quicktune.panel.seconds', { n: s })
  if (s < HOUR_S) return t('quicktune.panel.minutes', { n: Math.floor(s / MINUTE_S) })
  return t('quicktune.panel.hours', { n: Math.floor(s / HOUR_S) })
})
</script>

<template>
  <PanelCard v-if="store.on" class="above-dock shrink-0" data-testid="tune-panel">
    <div class="flex items-baseline justify-between gap-2 px-1">
      <h2 class="m-0 text-label font-semibold text-fg-muted">{{ t('quicktune.panel.title') }}</h2>
      <span class="tabular text-caption text-fg-muted" data-testid="tune-age">{{ age }}</span>
    </div>
    <StatusPill
      :label="label"
      :tone="tone"
      :class="{ 'opacity-50': vehicle?.stale }"
      :data-state="store.tune?.state ?? 'none'"
      data-testid="tune-state"
    />
    <p class="m-0 min-h-[3lh] px-1 text-caption" data-testid="tune-text">{{ text }}</p>
    <div class="border-t border-line px-1 pt-2 text-caption">
      <p class="m-0 flex justify-between gap-2">
        <span class="text-fg-muted">
          {{ channel === null ? t('quicktune.panel.switch') : t('quicktune.panel.switchOn', { n: channel }) }}
        </span>
        <span class="font-semibold" data-testid="tune-switch">{{
          position ? t(`firstSetup.switches.position.${position}`) : '—'
        }}</span>
      </p>
      <p class="m-0 min-h-[2lh] text-fg-muted" data-testid="tune-effect">{{ switchText }}</p>
    </div>
  </PanelCard>
</template>
