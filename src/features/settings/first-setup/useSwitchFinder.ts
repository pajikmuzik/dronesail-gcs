import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RC_PERIOD_MS } from '../fc/rcCalibration'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { movedChannel, positionOnChannel, reservedChannels } from './switches'

const LISTED = 16

/**
 * Finds the channel of a switch: from a list, or by moving it. `taken` are
 * channels that can't be used besides the sticks and the mode switch.
 */
export function useSwitchFinder<Role extends string>(options: {
  onFound: (role: Role, channel: number) => void
  taken?: () => readonly number[]
}) {
  const { t } = useI18n()
  const { vehicle, telemetry, isStale, param } = useSetupVehicle()

  const rc = computed(() => telemetry.value?.rc ?? null)
  const live = computed(() => rc.value !== null && !isStale(rc.value.age_ms, RC_PERIOD_MS))
  const reserved = computed(() => new Set([...reservedChannels(param), ...(options.taken?.() ?? [])]))
  const channels = computed(() =>
    Array.from({ length: LISTED }, (_, i) => i + 1)
      .filter((n) => !reserved.value.has(n) && param(`RC${n}_OPTION`) !== null)
      .map((n) => ({ value: String(n), label: t('setup.radio.channel', { n }) })),
  )
  /** Where the switch on `channel` is now; `null` without radio input. */
  const positionOf = (channel: number | null) =>
    live.value && channel !== null
      ? positionOnChannel(channel, rc.value?.channels_us[channel - 1], param)
      : null

  /** The role waiting for a switch to move, with the channels as they were when it started. */
  const waiting = ref<{ role: Role; before: readonly number[] } | null>(null)
  const listening = computed(() => waiting.value?.role ?? null)
  function listen(role: Role) {
    waiting.value =
      listening.value === role || !rc.value || !live.value
        ? null
        : { role, before: [...rc.value.channels_us] }
  }
  watch(
    () => rc.value?.channels_us,
    (now) => {
      if (!waiting.value || !now || !live.value) return
      const channel = movedChannel(waiting.value.before, now, reserved.value)
      if (channel === null) return
      options.onFound(waiting.value.role as Role, channel)
      waiting.value = null
    },
  )
  watch([live, () => vehicle.value?.system_id], ([is], [, before]) => {
    if (!is || vehicle.value?.system_id !== before) waiting.value = null
  })

  return { vehicle, param, live, channels, positionOf, listening, listen }
}
