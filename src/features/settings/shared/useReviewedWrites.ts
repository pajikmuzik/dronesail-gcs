import { computed, onBeforeUnmount, ref, shallowRef, watch, type Ref } from 'vue'
import { useParamsStore } from '@/stores/params'
import type { Param } from '@/services/paramsApi'
import { writeAll } from '../fc/rcCalibration'

/** One change to show before it is written: the parameter as it is now and its new value. */
export interface ReviewRow {
  name: string
  param: Param
  value: number
}
export interface Review<R extends ReviewRow = ReviewRow> {
  /** Values that would change. */
  rows: readonly R[]
  /** How many are right already. */
  same: number
  /** Names the vehicle does not have. */
  missing: readonly string[]
}
/** What happened to a batch: everything written, or stopped at `name`. */
export type WriteOutcome = { done: number; total: number; failed: string | null }

/**
 * A reviewed batch of parameter writes (ADR 0013, ADR 0029): the pilot sees
 * every value as old and new, unticks what they don't want, and one Write
 * sends the rest, one parameter at a time, each read back. Disarmed only.
 *
 * While the review is open every parameter field is read-only, so nothing
 * changes what it shows. Arming, losing the vehicle, switching to another one
 * or a value changed by someone else ends it unwritten; the same is checked
 * before every single write.
 */
export function useReviewedWrites<R extends ReviewRow>(
  live: Readonly<Ref<Review<R>>>,
  options: {
    /** Whether a row starts ticked; all do by default. */
    startsTicked?: (row: R) => boolean
    /** Someone else changed a value the open review shows. */
    onOutdated?: () => void
  } = {},
) {
  const params = useParamsStore()
  const lockKey = Symbol('reviewed writes')

  const phase = ref<'closed' | 'review' | 'written'>('closed')
  const ticked = ref<ReadonlySet<string>>(new Set())
  const failed = ref(false)
  /** Values written so far; `null` while nothing is being written. */
  const progress = ref<number | null>(null)
  const total = ref(0)

  const vehicle = computed(() => params.vehicle)
  /** Why nothing can be reviewed or written now. */
  const blocked = computed<'offline' | 'armed' | 'busy' | null>(() => {
    if (!vehicle.value || vehicle.value.stale) return 'offline'
    if (vehicle.value.armed) return 'armed'
    return params.busy || params.taskRunning || (params.writing !== null && progress.value === null)
      ? 'busy'
      : null
  })

  /** Kept still while writing, so the table does not shrink under the pilot. */
  const frozen = shallowRef<Review<R> | null>(null)
  const review = computed(() => frozen.value ?? live.value)
  const chosen = computed(() => review.value.rows.filter((r) => ticked.value.has(r.name)))
  function tick(name: string, on: boolean) {
    const next = new Set(ticked.value)
    if (on) next.add(name)
    else next.delete(name)
    ticked.value = next
  }

  /** What the review was built on: if it changes, no row moves under the pointer; the review ends. */
  const reviewed = computed(() =>
    [...live.value.rows.map((r) => `${r.name}=${r.param.value}>${r.value}`), ...live.value.missing].join(),
  )
  let basis = ''
  /** The vehicle the review is for. */
  let systemId: number | null = null
  const usable = () => {
    const v = vehicle.value
    return !!v && v.system_id === systemId && !v.stale && !v.armed
  }

  function open(): boolean {
    if (blocked.value || !vehicle.value) return false
    systemId = vehicle.value.system_id
    failed.value = false
    ticked.value = new Set(
      live.value.rows.filter((r) => options.startsTicked?.(r) ?? true).map((r) => r.name),
    )
    basis = reviewed.value
    phase.value = 'review'
    return true
  }
  function close() {
    if (progress.value === null) phase.value = 'closed'
  }

  let unmounted = false
  /** Writes the ticked rows; `null` when it could not start. */
  async function write(): Promise<WriteOutcome | null> {
    const target = systemId
    const writes = chosen.value.map(({ name, value }) => ({ name, value }))
    if (phase.value !== 'review' || target === null || writes.length === 0) return null
    if (progress.value !== null || blocked.value || !usable()) return null
    frozen.value = live.value
    total.value = writes.length
    progress.value = 0
    const result = await writeAll(
      writes,
      // Checked before every write: arming, losing or switching the vehicle stops the rest.
      (name, value) =>
        usable()
          ? params.write(name, value, { quiet: true, systemId: target })
          : Promise.resolve({ kind: 'cancelled' } as const),
      (done) => (progress.value = done),
    )
    progress.value = null
    frozen.value = null
    basis = reviewed.value
    if (unmounted) params.setWriteLock(lockKey, false)
    failed.value = result.failed !== null
    if (!usable()) phase.value = 'closed'
    else if (!result.failed) phase.value = 'written'
    return { done: result.done, total: writes.length, failed: result.failed?.name ?? null }
  }

  // Arming, losing the vehicle or switching to another ends a review unwritten.
  watch([() => vehicle.value?.system_id, () => vehicle.value?.stale, () => vehicle.value?.armed], () => {
    if (progress.value !== null) return
    if (phase.value === 'review' && !usable()) phase.value = 'closed'
    if (phase.value === 'written' && vehicle.value?.system_id !== systemId) phase.value = 'closed'
  })
  watch(reviewed, (now) => {
    if (phase.value !== 'review' || progress.value !== null || now === basis) return
    phase.value = 'closed'
    if (usable()) options.onOutdated?.()
  })
  // While the review is open, fields stay read-only: nothing changes what it shows.
  watch(
    () => phase.value === 'review',
    (on) => params.setWriteLock(lockKey, on),
  )
  onBeforeUnmount(() => {
    unmounted = true
    // A write in progress keeps the fields locked until it has ended.
    if (phase.value === 'review' && progress.value === null) params.setWriteLock(lockKey, false)
  })

  return { phase, review, ticked, tick, chosen, failed, progress, total, blocked, open, close, write }
}
