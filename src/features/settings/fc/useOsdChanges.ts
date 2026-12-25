import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { useParamsStore } from '@/stores/params'
import { sameValue } from '../parameters/paramView'

/** New values by parameter name. */
export type Values = ReadonlyMap<string, number>
const NONE: Values = new Map()

/** Steps with the keyboard or the +/− buttons are written together this long after the last one. */
export const NUDGE_SETTLE_MS = 700

/**
 * How the OSD editor writes (ADR 0014). A place is two parameters, so letting
 * go of an item writes X, then Y, each checked. Disarmed that happens at
 * once and `undo` puts the last change back. Armed, changes collect in
 * `waiting` until the pilot holds Write. Nothing goes to a vehicle other than
 * the one the change was made on.
 */
export function useOsdChanges() {
  const params = useParamsStore()
  const lockKey = Symbol('osd')

  const vehicle = computed(() => params.vehicle)
  const byName = computed(() => new Map((params.current?.params ?? []).map((p) => [p.name, p])))

  /** Under the pointer or being stepped, not written yet. */
  const preview = shallowRef<Values>(NONE)
  /** Made while armed, or left when the vehicle stopped answering: written only when the pilot says so. */
  const waiting = shallowRef<Values>(NONE)
  /** On the way to the vehicle, in order. */
  interface Queued {
    values: Values
    held: boolean
    systemId: number
    undoes: boolean
  }
  const queue = shallowRef<readonly Queued[]>([])
  const writing = computed(() => queue.value.length > 0)
  /** What the last change replaced. */
  const undoable = shallowRef<Values>(NONE)
  /** The last change is on the vehicle. */
  const saved = ref(false)

  /** The vehicle's values with every change the pilot made laid over them. */
  const values = computed(() => {
    const all = new Map<string, number | null>([...byName.value].map(([name, p]) => [name, p.value]))
    for (const layer of [...queue.value.map((q) => q.values), waiting.value, preview.value])
      for (const [name, value] of layer) all.set(name, value)
    return all
  })

  /** Another part of the app holds the parameters, or there is no live vehicle. */
  const locked = computed(
    () =>
      !vehicle.value ||
      vehicle.value.stale ||
      !params.current ||
      params.busy ||
      (params.writeLock && !writing.value),
  )

  const merged = (a: Values, b: Values): Values => new Map([...a, ...b])
  const without = (values: Values, names: Iterable<string>): Values => {
    const next = new Map(values)
    for (const name of names) next.delete(name)
    return next
  }

  // ---- making changes --------------------------------------------------------------

  /** Runs while steps are shown but not written yet. */
  let settle: ReturnType<typeof setTimeout> | null = null
  function stopSettling() {
    if (settle !== null) clearTimeout(settle)
    settle = null
  }

  /** Shows a change without writing it (dragging); steps still waiting are written first. */
  function show(change: Values) {
    if (settle !== null) flush()
    preview.value = change
  }
  /** Drops what is only shown. */
  function hide() {
    stopSettling()
    preview.value = NONE
  }
  /** A drag was broken off, or a tap moved nothing: finished steps stay. */
  function cancelDrag() {
    if (settle === null) hide()
  }
  /** The pilot leaves the screen: finished steps are written, a drag still in the hand is not. */
  function leave() {
    if (settle !== null) flush()
    else hide()
  }
  /** Shows a step and writes it once the pilot has stopped stepping. */
  function step(change: Values) {
    if (locked.value) return
    // Stepping another item first finishes this one.
    if ([...preview.value.keys()].some((name) => !change.has(name))) flush()
    stopSettling()
    preview.value = change
    settle = setTimeout(flush, NUDGE_SETTLE_MS)
  }
  /** Writes what is shown now. */
  function flush() {
    stopSettling()
    const change = preview.value
    preview.value = NONE
    commit(change)
  }

  function commit(change: Values, { undoes = false } = {}) {
    // Steps of another item come first.
    if (settle !== null) flush()
    preview.value = NONE
    const v = vehicle.value
    if (!v) return
    // Against what the vehicle will hold: a second change may come before the first is written.
    const real = new Map(
      [...change].filter(([name, value]) => {
        const p = byName.value.get(name)
        const queued = queue.value.some((q) => q.values.has(name))
        return p !== undefined && (queued || !sameValue(value, p))
      }),
    )
    // Moved back to where it was: nothing waits for it any more.
    waiting.value = without(waiting.value, change.keys())
    if (real.size === 0) return
    saved.value = false
    if (v.armed || locked.value) waiting.value = merged(waiting.value, real)
    else enqueue(real, false, undoes)
  }

  /** The pilot held Write (armed) or pressed it (disarmed since). */
  function writeWaiting(held: boolean) {
    const v = vehicle.value
    if (!v || locked.value || waiting.value.size === 0 || (v.armed && !held)) return
    const change = waiting.value
    waiting.value = NONE
    enqueue(change, held, false)
  }
  function discard() {
    waiting.value = NONE
  }
  /** Puts the last change back and returns it; steps not written yet are only dropped. */
  function undo(): Values {
    if (settle !== null) {
      hide()
      return NONE
    }
    const back = undoable.value
    undoable.value = NONE
    commit(back, { undoes: true })
    return back
  }

  // ---- writing ---------------------------------------------------------------------

  function enqueue(change: Values, held: boolean, undoes: boolean) {
    const systemId = vehicle.value!.system_id
    queue.value = [...queue.value, { values: change, held, systemId, undoes }]
    if (queue.value.length === 1) void run()
  }

  /** Resolves when no other field is being written and no list is being read. */
  function free(): Promise<void> {
    return new Promise((resolve) => {
      const stop = watch(
        () => params.writing === null && !params.busy,
        (now) => {
          if (!now) return
          queueMicrotask(() => stop())
          resolve()
        },
        { immediate: true },
      )
    })
  }

  /**
   * The vehicle armed or stopped answering while changes were being written:
   * the rest of this one, and the later ones the pilot has not held Write
   * for, wait. The newest value of each parameter wins.
   */
  function setAside(rest: Values, systemId: number, stale: boolean) {
    let left = rest
    const stay: Queued[] = []
    for (const later of queue.value.slice(1)) {
      if (later.systemId === systemId && (stale || !later.held)) left = merged(left, later.values)
      else {
        stay.push(later)
        if (later.systemId === systemId) left = without(left, later.values.keys())
      }
    }
    queue.value = [queue.value[0]!, ...stay]
    waiting.value = merged(left, waiting.value)
  }

  async function run() {
    params.setWriteLock(lockKey, true)
    while (queue.value.length > 0) {
      const { values: change, held, systemId, undoes } = queue.value[0]!
      const before = new Map<string, number>()
      const done: string[] = []
      let stopped = false
      for (const [name, value] of change) {
        await free()
        const v = vehicle.value
        if (v?.system_id !== systemId) {
          stopped = true
          break
        }
        if (v.stale || (v.armed && !held)) {
          setAside(without(change, done), systemId, v.stale)
          stopped = true
          break
        }
        const old = byName.value.get(name)?.value ?? null
        const error = await params.write(name, value, { quiet: true, systemId, held })
        if (error !== null) {
          // Armed before the app could know: the change waits for the hold.
          if (error.kind === 'armed' && vehicle.value?.system_id === systemId)
            setAside(without(change, done), systemId, false)
          stopped = true
          break
        }
        done.push(name)
        if (old !== null) before.set(name, old)
      }
      if (vehicle.value?.system_id === systemId && before.size > 0) {
        undoable.value = undoes ? NONE : before
        saved.value = !stopped
      }
      queue.value = queue.value.slice(1)
    }
    params.setWriteLock(lockKey, false)
  }

  // Changes belong to the vehicle they were made on.
  watch(
    () => vehicle.value?.system_id,
    () => {
      hide()
      waiting.value = NONE
      undoable.value = NONE
      saved.value = false
    },
  )
  onBeforeUnmount(leave)

  return {
    values,
    locked,
    waiting,
    writing,
    undoable,
    saved,
    show,
    cancelDrag,
    leave,
    step,
    commit,
    writeWaiting,
    discard,
    undo,
  }
}
