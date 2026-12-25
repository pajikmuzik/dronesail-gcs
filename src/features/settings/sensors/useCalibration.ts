import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { AccelPose, VehicleAction } from '@/services/gcsApi'
import { useFlightStore } from '@/stores/flight'
import { useSetupVehicle } from '../setup/useSetupVehicle'

/** The order ArduPilot asks for them (`ACCELCAL_VEHICLE_POS` 1–6). */
export const POSES: readonly AccelPose[] = [
  'level',
  'left_side',
  'right_side',
  'nose_down',
  'nose_up',
  'back',
]
/** A running calibration repeats itself every second or two; silent for this long, it is over or lost (as in the core). */
export const SILENT_MS = 10_000
/** Compass results repeat every second or two; older ones may be gone, and the core refuses to save them. */
export const RESULTS_FRESH_MS = 5_000

/**
 * The calibrations of the active vehicle (ADR 0012). The core follows them,
 * so they go on, and are shown again, when the page is closed and reopened.
 */
export function useCalibration() {
  const { t } = useI18n()
  const { vehicle } = useSetupVehicle()
  const flight = useFlightStore()

  const accel = computed(() => vehicle.value?.calibration.accel ?? null)
  const compass = computed(() => vehicle.value?.calibration.compass ?? null)
  const silent = (c: { age_ms: number } | null) => c !== null && c.age_ms > SILENT_MS

  const pending = (kind: VehicleAction['kind']) => flight.pending.has(kind)

  const accelRunning = computed(
    () => accel.value !== null && ['starting', 'waiting', 'sampling'].includes(accel.value.stage),
  )
  const compassRunning = computed(() => compass.value?.stage === 'running')
  // An unanswered start is not silence: the gyros may take half a minute.
  const accelSilent = computed(
    () => accelRunning.value && silent(accel.value) && !pending('start_accel_calibration'),
  )
  const compassSilent = computed(() =>
    compass.value?.stage === 'review'
      ? compass.value.age_ms > RESULTS_FRESH_MS
      : compassRunning.value && silent(compass.value),
  )

  /** Nothing can be sent now: no vehicle to hear it, or it is armed. */
  const offline = computed(() => {
    if (!vehicle.value || vehicle.value.stale) return t('sensors.calibration.lost')
    if (vehicle.value.armed) return t('sensors.calibration.armed')
    return null
  })
  /** Why no calibration can start now, shown beside the button. */
  const blocked = computed(() => {
    if (offline.value) return offline.value
    const busy = (accelRunning.value && !accelSilent.value) || (compassRunning.value && !compassSilent.value)
    return busy ? t('sensors.calibration.busy') : null
  })

  /** Sends one step; refusals are toasted with the vehicle's own reason. */
  async function send(action: VehicleAction, label: string): Promise<boolean> {
    const v = vehicle.value
    if (!v || pending(action.kind)) return false
    return flight.run(v.system_id, action, label, { quietAccept: true })
  }

  return {
    vehicle,
    accel,
    compass,
    accelRunning,
    compassRunning,
    accelSilent,
    compassSilent,
    offline,
    blocked,
    pending,
    send,
  }
}
