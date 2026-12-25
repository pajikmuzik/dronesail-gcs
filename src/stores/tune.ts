import { defineStore } from 'pinia'
import { computed, ref, shallowRef, watch } from 'vue'
import {
  ALL_GAINS,
  isUnsaved,
  readTune,
  type Tune,
  type TuneState,
} from '@/features/settings/first-setup/tuneMessages'
import { useGcsStore } from './gcs'
import { lastAt, useMessagesStore } from './messages'
import { useParamsStore } from './params'

type Gains = ReadonlyMap<string, number>

interface Result {
  systemId: number
  board: string | null
  /** The gains from before the tune; `null` when the app can't be sure of them. */
  before: Gains | null
  /** The drone said that it saved the new gains. */
  saved: boolean
  /** Time of the message that ended it, or of the last one heard. */
  at: number
  /** What an unconfirmed tune replaced; it counts again if that tune was put back. */
  previous: Result | null
}

/** `unconfirmed`: on the ground after a tune, without a word about its gains. */
export type ShownState = TuneState | 'unconfirmed'

/**
 * Follows a QuickTune tune of the active vehicle (ADR 0029). Only listens and
 * reads. It lives in a store, started by the shell, because the gains from
 * before a tune are known only at the moment it begins, whatever page is open.
 */
export const useTuneStore = defineStore('tune', () => {
  const gcs = useGcsStore()
  const messages = useMessagesStore()
  const params = useParamsStore()

  const vehicle = computed(() => gcs.activeVehicle)

  // ---- which flight controller speaks ---------------------------------------------
  // Two drones can use the same system id one after the other. What was said before
  // the present one was there is not its own.
  const since = ref<Record<number, number>>({})
  const boards = new Map<number, { id: string; lostAt: number | null }>()
  /** Just after everything heard so far, by the messages' own clock. */
  const next = () => (messages.list[0] ? lastAt(messages.list[0]) + 1 : 0)
  watch(
    [() => vehicle.value?.system_id, () => vehicle.value?.unique_id ?? null],
    ([systemId, id]) => {
      if (systemId === undefined) return
      const known = boards.get(systemId)
      if (id === null) {
        // Unknown again after a restart, until it is asked.
        if (known) known.lostAt ??= next()
        return
      }
      if (known && known.id !== id) since.value = { ...since.value, [systemId]: known.lostAt ?? next() }
      boards.set(systemId, { id, lostAt: null })
    },
    { immediate: true, flush: 'sync' },
  )
  const heard = computed(() => {
    const id = vehicle.value?.system_id
    if (id === undefined) return null
    const from = since.value[id] ?? 0
    return readTune(
      messages.list.filter((m) => lastAt(m) >= from),
      id,
    )
  })

  // ---- the state ------------------------------------------------------------------
  /** The last message of a tune that ended on the ground, per vehicle: arming again does not revive it. */
  const landed = ref<Record<number, number>>({})
  watch(
    [heard, () => vehicle.value?.armed],
    ([now, armed]) => {
      if (vehicle.value && now && isUnsaved(now.state) && armed === false)
        landed.value = { ...landed.value, [vehicle.value.system_id]: now.at }
    },
    { immediate: true, flush: 'sync' },
  )
  const tune = computed<(Omit<Tune, 'state'> & { state: ShownState }) | null>(() => {
    const now = heard.value
    const v = vehicle.value
    // The script puts unsaved gains back on the ground, and says so. If nothing was heard, either
    // that message or "saved" got lost.
    if (now && v && isUnsaved(now.state) && (!v.armed || now.at <= (landed.value[v.system_id] ?? 0)))
      return { ...now, state: 'unconfirmed', axis: null }
    return now
  })

  /** On for the active vehicle: by its parameters, or by its messages while those are not read. */
  const on = computed(() => {
    if (vehicle.value?.class !== 'copter') return false
    if (!params.current) return tune.value !== null
    return (params.current.params.find((p) => p.name === 'QUIK_ENABLE')?.value ?? 0) >= 1
  })

  // ---- the gains from before ----------------------------------------------------
  /** The list was read during a tune, so it may hold gains that were only tried. */
  let tried = false
  watch(
    () => params.busy,
    (busy) => {
      if (busy) tried = isUnsaved(heard.value?.state) && vehicle.value?.armed === true
    },
    { flush: 'sync' },
  )
  function gains(): Gains | null {
    if (!params.current || params.outdated || tried) return null
    const found = params.current.params.filter((p) => ALL_GAINS.includes(p.name) && p.value !== null)
    return found.length > 0 ? new Map(found.map((p) => [p.name, p.value as number])) : null
  }

  const last = shallowRef<Result | null>(null)
  /** The parameters were read again since the tune ended. */
  const checked = ref(false)
  let begun: { systemId: number; before: Gains | null } | null = null

  const isOwn = (r: Result | null): r is Result => {
    const v = vehicle.value
    if (!r || !v || r.systemId !== v.system_id) return false
    return r.board === null || v.unique_id === null || v.unique_id === r.board
  }
  /** What the gains were when a tune begins. The script reports a gain only when it saves it. */
  function before(fromStart: boolean): Gains | null {
    // Nothing was read since the last tune: some of its gains may not have been heard.
    // What is sure are the gains from before that one.
    if (isOwn(last.value) && !checked.value) return last.value.before
    return fromStart ? gains() : null
  }

  watch(
    [() => vehicle.value?.system_id, () => since.value, () => tune.value?.state, () => tune.value?.at],
    ([systemId, from, state, at], [, oldFrom]) => {
      if (begun && (begun.systemId !== systemId || from !== oldFrom)) begun = null
      if (systemId === undefined || state === undefined || at === undefined) return
      if (state === 'tuning' || state === 'done') {
        begun ??= { systemId, before: before(tune.value?.fromStart ?? false) }
        return
      }
      // It may go on after an error.
      if (state === 'error') return
      const own = isOwn(last.value) ? last.value : null
      if (state === 'saved' || state === 'unconfirmed') {
        if (begun || !own || at > own.at) {
          // "Saved" may come just after the news of the landing: it is the same tune.
          const late = !begun && own && !own.saved ? own : null
          last.value = {
            systemId,
            board: vehicle.value?.unique_id ?? null,
            before: begun ? begun.before : (late?.before ?? null),
            saved: state === 'saved',
            at,
            previous: state === 'unconfirmed' && own?.saved ? own : null,
          }
          checked.value = false
        }
      } else if ((state === 'reverted' || state === 'aborted') && !begun && own && !own.saved) {
        // Late news of the tune that ended unconfirmed.
        last.value = own.previous && { ...own.previous }
        checked.value = false
      }
      begun = null
    },
    { immediate: true, flush: 'sync' },
  )

  const result = computed(() => (isOwn(last.value) ? last.value : null))

  const canCheck = computed(() => {
    const v = vehicle.value
    return !!v && !v.stale && !v.armed && !v.starting && !params.busy && !params.writeLock
  })
  /** Reads the parameters from the drone, for what it really has after the tune. */
  async function check() {
    if (!result.value || !canCheck.value) return
    const of = result.value
    if ((await params.download()) && last.value === of) checked.value = true
  }

  return { tune, on, result, checked, canCheck, check }
})
