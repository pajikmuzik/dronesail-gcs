import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useFlightStore } from '@/stores/flight'
import { useParamsStore } from '@/stores/params'

/**
 * Rebooting the flight controller from Settings (M4.2 rules): only while the
 * vehicle is connected, fresh and disarmed, always behind a confirm dialog
 * that names the parameters waiting for it. One reboot at a time (the flight
 * store tracks the command in flight for every page). A successful reboot
 * clears the "reboot needed" list.
 */
export function useVehicleReboot() {
  const { t } = useI18n()
  const params = useParamsStore()
  const flight = useFlightStore()

  const armed = computed(() => params.vehicle?.armed ?? false)
  const rebooting = computed(() => flight.pending.has('reboot'))
  const canReboot = computed(
    () => params.vehicle !== null && !params.vehicle.stale && !armed.value && !rebooting.value,
  )
  const pending = computed(() => params.pendingReboot)
  const dialogDescription = computed(() =>
    pending.value.length > 0
      ? `${t('params.reboot.dialog', { names: pending.value.join(', ') })} ${t('flight.rebootDialog.description')}`
      : t('flight.rebootDialog.description'),
  )

  /** Resolves `true` once the vehicle accepted it. */
  async function reboot(): Promise<boolean> {
    // Checked again at confirm time: the vehicle may have armed, gone stale
    // or been rebooted from another page while the dialog was open.
    const v = params.vehicle
    if (!v || !canReboot.value) return false
    if (!(await flight.run(v.system_id, { kind: 'reboot' }, t('flight.action.reboot')))) return false
    params.clearRebootNeeded()
    return true
  }

  return { canReboot, rebooting, pending, dialogDescription, reboot }
}
