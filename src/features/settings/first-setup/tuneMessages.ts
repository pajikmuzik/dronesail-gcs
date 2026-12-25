import type { StatusMessage } from '@/services/gcsApi'
import { lastAt } from '@/stores/messages'

/**
 * Where a QuickTune tune stands, read from the script's own messages
 * (`VTOL-quicktune.lua`, 4.5 to 4.7). The script sends nothing between them
 * and a radio can lose any of them, so this is the last known state, with
 * the time of the message that gave it.
 */
export type TuneState =
  /** The script runs; no tune since it started. */
  | 'ready'
  /** The switch asked for a tune on the ground. */
  | 'notFlying'
  | 'tuning'
  /** All axes are done, the new gains are not saved. */
  | 'done'
  | 'saved'
  /** The old gains are back: switch on Low, landed or disarmed. */
  | 'reverted'
  /** The script stopped the tune because the drone shook too much; the old gains are back. */
  | 'aborted'
  /** The script failed. It may have left the new gains active. */
  | 'error'

export const TUNE_AXES = ['RLL', 'PIT', 'YAW'] as const
export type TuneAxis = (typeof TUNE_AXES)[number]

export interface Tune {
  state: TuneState
  /** The axis worked on, while tuning. */
  axis: TuneAxis | null
  /** While tuning or done: its first message was heard, so it is known when it began. */
  fromStart: boolean
  /** Unix time of the message that says so. */
  at: number
}

const LOADED = /^Quicktune for multicopter loaded/i
/** "Starting RLL tune", "RLL_P 0.1234 sr:1.23", "adjusting RLL_P 0.1 -> 0.2", "limiting …", "Tuning: RLL_D done". */
const WORKS_ON = /^(?:Starting |adjusting |limiting |Tuning: )?(RLL|PIT|YAW)(?:_[A-Z]+ | tune$)/
const AXIS_DONE = /^Tuning: (?:RLL|PIT|YAW) done$/
/** Other scripts send the same errors, so it must name this one (`VTOL-quicktune.lua:12: …`). */
const FAILED = /^(?:Internal Error|Lua): .*vtol-quicktune/i

/** New gains are active and not saved. */
export const isUnsaved = (state: TuneState | undefined) => state === 'tuning' || state === 'done'

function next(now: Tune | null, text: string, at: number): Tune | null {
  const known = isUnsaved(now?.state) && !!now?.fromStart
  const to = (state: TuneState, axis: TuneAxis | null = null): Tune => ({
    state,
    axis,
    fromStart: isUnsaved(state) && known,
    at,
  })
  if (LOADED.test(text)) return to('ready')
  if (FAILED.test(text)) return to('error')
  if (text === 'Tuning: starting tune') return { ...to('tuning'), fromStart: true }
  if (text === 'Tuning: DONE') return to('done')
  if (text === 'Tuning: saved') return to('saved')
  if (text === 'Tuning: reverted') return to('reverted')
  if (text.startsWith('Tuning: attitude error')) return to('aborted')
  // Also comes every 5 s after a landing with the switch left on "tune": it must not hide the result.
  if (text.startsWith('Tuning: Must be flying'))
    return now && now.state !== 'ready' && now.state !== 'notFlying' ? now : to('notFlying')
  if (AXIS_DONE.test(text)) return to('tuning')
  const axis = WORKS_ON.exec(text)?.[1] as TuneAxis | undefined
  // A gain step proves a tune, also when its first messages were lost.
  return axis ? to('tuning', axis) : now
}

/** The tune of one vehicle, or `null` when its messages say nothing about QuickTune. */
export function readTune(messages: readonly StatusMessage[], systemId: number): Tune | null {
  return messages
    .filter((m) => m.system_id === systemId)
    .sort((a, b) => lastAt(a) - lastAt(b) || a.seq - b.seq)
    .reduce<Tune | null>((now, m) => next(now, m.text.trim(), lastAt(m)), null)
}

/** The gains the script tunes, per axis. It also sets filters and `SMAX`. */
export const TUNE_GAINS = ['P', 'I', 'D'] as const
export const gainName = (axis: TuneAxis, gain: (typeof TUNE_GAINS)[number]) => `ATC_RAT_${axis}_${gain}`
export const ALL_GAINS = TUNE_AXES.flatMap((axis) => TUNE_GAINS.map((gain) => gainName(axis, gain)))
