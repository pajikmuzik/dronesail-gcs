import { defineStore } from 'pinia'
import { reactive, ref } from 'vue'
import {
  flightModes,
  vehicleAction,
  type ActionResult,
  type FlightMode,
  type VehicleAction,
  type VehicleClass,
} from '@/services/gcsApi'
import { errorMessage } from '@/services/settingsApi'
import { useMessagesStore } from '@/stores/messages'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/** How long after a refusal to wait for the vehicle's reason (STATUSTEXT). */
export const REASON_WAIT_MS = 400
/** Messages this long before the command count as its reason. */
const REASON_LOOKBACK_MS = 1500

export type ActionKind = VehicleAction['kind']

/**
 * Flight actions for the Live view: sends them through the core, tracks
 * which are in flight, and reports every outcome as a toast. A refusal
 * carries the vehicle's own reason when it sent one (e.g. "PreArm: …").
 */
export const useFlightStore = defineStore('flight', () => {
  const pending = reactive(new Set<ActionKind>())
  const modes = ref<Record<string, FlightMode[]>>({})

  async function loadModes(vehicleClass: VehicleClass) {
    if (modes.value[vehicleClass]) return
    try {
      modes.value = { ...modes.value, [vehicleClass]: await flightModes(vehicleClass) }
    } catch (error) {
      console.error('flight modes', error)
    }
  }

  /**
   * Runs an action; resolves `true` when the vehicle accepted it. With
   * `quietAccept`, acceptance shows no toast (the page itself shows the
   * result); refusals and failures always do.
   */
  async function run(
    systemId: number,
    action: VehicleAction,
    label: string,
    options: { quietAccept?: boolean } = {},
  ): Promise<boolean> {
    const t = i18n.global.t
    const toasts = useToastStore()
    const startedAt = Date.now()
    pending.add(action.kind)
    let result: ActionResult
    try {
      result = await vehicleAction({ system_id: systemId, action })
    } catch (error) {
      toasts.push({
        tone: 'bad',
        title: t('flight.result.error', { action: label }),
        description: errorMessage(error),
      })
      return false
    } finally {
      pending.delete(action.kind)
    }

    switch (result.outcome) {
      case 'accepted':
        if (!options.quietAccept)
          toasts.push({ tone: 'ok', title: t('flight.result.accepted', { action: label }) })
        return true
      case 'rejected': {
        await new Promise((resolve) => setTimeout(resolve, REASON_WAIT_MS))
        const reasons = useMessagesStore()
          .problemsSince(systemId, startedAt - REASON_LOOKBACK_MS)
          .slice(0, 3)
          .map((m) => m.text)
        toasts.push({
          tone: 'bad',
          title: t('flight.result.rejected', { action: label }),
          description:
            reasons.length > 0
              ? reasons.join(' · ')
              : t('flight.result.rejectedDetail', {
                  command: result.command,
                  result: t(`flight.rejection.${result.result}`),
                }),
        })
        return false
      }
      case 'timed_out':
        toasts.push({
          tone: 'bad',
          title: t('flight.result.timedOut', { action: label }),
          description: t('flight.result.timedOutDetail', { command: result.command }),
        })
        return false
      case 'unavailable':
        toasts.push({
          tone: 'warn',
          title: t('flight.result.unavailable', { action: label }),
          description: t(`flight.unavailable.${result.reason}`),
        })
        return false
    }
  }

  return { pending, modes, loadModes, run }
})
