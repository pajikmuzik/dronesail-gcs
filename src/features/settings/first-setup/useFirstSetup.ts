import { computed } from 'vue'
import { useArmingReportStore } from '@/stores/armingReport'
import { useSetupConfirmationsStore } from '@/stores/setupConfirmations'
import { RC_PERIOD_MS } from '../fc/rcCalibration'
import { GPS_PERIOD_MS } from '../sensors/sensorView'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { resolveParam } from '../shared/paramAliases'
import { confirmBasis, isHelicopter, stepsOf, stillHolds, type ConfirmId } from './stepState'

/** `SYS_STATUS` is asked for at least once a second. */
const HEALTH_PERIOD_MS = 1000

/** The first-setup guide for the active vehicle: its step states and the pilot's confirmations. */
export function useFirstSetup() {
  const { vehicle, telemetry, isStale, params } = useSetupVehicle({ withParams: true })
  const confirmations = useSetupConfirmationsStore()
  const armingReport = useArmingReportStore()

  const values = computed(() => new Map((params.current?.params ?? []).map((p) => [p.name, p.value])))
  /** By the newest name; `null` when the vehicle does not have it. */
  const param = (name: string): number | null => {
    const own = resolveParam(name, (n) => values.value.has(n))
    return own === null ? null : (values.value.get(own) ?? null)
  }

  function confirmed(id: ConfirmId): boolean {
    const given = vehicle.value && confirmations.given(vehicle.value, id)
    return !!given && stillHolds(given, confirmBasis(id, values.value))
  }
  async function confirm(id: ConfirmId, yes: boolean) {
    if (!vehicle.value || !loaded.value) return
    await confirmations.set(vehicle.value, id, yes ? confirmBasis(id, values.value) : null)
  }

  /**
   * The list is the drone's own now: it is heard, and did not restart or
   * change since the read, also while it is read again. Back after a silence,
   * it counts only once its clock told that it did not restart meanwhile.
   */
  const loaded = computed(
    () =>
      params.current !== null &&
      vehicle.value?.stale === false &&
      !vehicle.value.restart_unknown &&
      !params.listFromBefore &&
      !params.refreshFailed,
  )

  const steps = computed(() =>
    stepsOf({
      param,
      loaded: loaded.value,
      telemetry: telemetry.value,
      lost: vehicle.value?.stale ?? true,
      armed: vehicle.value?.armed ?? false,
      rcStale: isStale(telemetry.value?.rc?.age_ms, RC_PERIOD_MS),
      healthStale: isStale(telemetry.value?.health?.age_ms, HEALTH_PERIOD_MS) || armingReport.passIsOld,
      gpsStale: isStale(telemetry.value?.gps?.age_ms, GPS_PERIOD_MS),
      rebootPending: params.pendingReboot.length > 0,
      confirmed,
    }),
  )

  /** Why the guide has no steps for this vehicle. */
  const unsuitable = computed<'notCopter' | 'helicopter' | null>(() => {
    if (!vehicle.value) return null
    if (vehicle.value.class !== 'copter') return 'notCopter'
    return isHelicopter(param) ? 'helicopter' : null
  })

  return { vehicle, telemetry, params, param, steps, loaded, unsuitable, confirm }
}
