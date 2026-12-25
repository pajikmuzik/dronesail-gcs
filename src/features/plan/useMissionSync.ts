import { onScopeDispose, ref, watch } from 'vue'
import { useGcsStore } from '@/stores/gcs'
import { usePlanStore } from '@/stores/plan'

type List = ReturnType<ReturnType<typeof usePlanStore>['vehicleList']>

/** Wait after a vehicle appears before reading its mission in the background. */
export const SYNC_DELAY_MS = 3000
/** Wait after a read that failed; a slow link needs its time for telemetry. */
export const SYNC_RETRY_MS = 30_000

/**
 * Reads the active vehicle's mission in the background, so that Live can
 * show it: when the vehicle appears, and again when it reports another item
 * count (another ground station changed or cleared the mission).
 */
export function useMissionSync(): void {
  const gcs = useGcsStore()
  const plan = usePlanStore()

  let timer: ReturnType<typeof setTimeout> | null = null
  /** The list as last read here, and the count reported at that time. */
  let readAt: { list: List; total: number | null } | null = null
  /** From before the vehicle appeared; it may be another one with this id. */
  let unverified: List = null
  /** The vehicle reports counts, so "no count" means an empty mission. */
  let counts = false
  /** After a failed read: when to try again. */
  const retryAt = ref(0)

  const id = () => gcs.activeVehicle?.system_id ?? null
  const total = () => gcs.activeVehicle?.telemetry.mission?.total ?? null
  const list = () => plan.vehicleList('mission')

  function outdated(): boolean {
    const known = list()
    if (known === null || known === unverified) return true
    const now = total()
    // `MISSION_CURRENT.total` leaves out home, the first item of the list,
    // and is 0 (here `null`) for an empty mission (ADR 0006).
    const fits = now === null ? !counts || known.length <= 1 : now === known.length - 1
    if (fits) readAt = null
    // A count that a read didn't settle is not asked about again.
    return !fits && !(readAt?.list === known && readAt.total === now)
  }

  function clear() {
    if (timer) clearTimeout(timer)
    timer = null
  }

  async function read() {
    timer = null
    const vehicleId = id()
    if (vehicleId === null || !outdated()) return
    const reported = total()
    const done = await plan.syncFromVehicle('mission')
    // Another vehicle by now: this result says nothing about it.
    if (id() !== vehicleId) return
    if (done) {
      unverified = null
      // Only if the count stood still: a later one is a new question.
      readAt = total() === reported ? { list: list(), total: reported } : null
    }
    retryAt.value = done ? 0 : Date.now() + SYNC_RETRY_MS
  }

  // One getter per value: a getter that returns an array returns a new one
  // each time, so every telemetry update would start the wait again.
  watch(
    [id, () => gcs.activeVehicle?.stale ?? true, total, list, () => plan.transfer !== null, retryAt],
    ([vehicleId, stale, count, , busy], [previousId]) => {
      clear()
      if (vehicleId !== previousId) {
        retryAt.value = 0
        unverified = list()
        counts = false
      }
      if (count !== null) counts = true
      if (vehicleId === null || stale || busy || !outdated()) return
      timer = setTimeout(() => void read(), Math.max(SYNC_DELAY_MS, retryAt.value - Date.now()))
    },
    { immediate: true },
  )
  onScopeDispose(clear)
}
