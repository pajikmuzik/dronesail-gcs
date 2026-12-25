import { RC_LIMIT_MAX_US, RC_LIMIT_MIN_US } from '../setup/setupStatus'

/**
 * RC calibration as a pure state machine. While capturing, every
 * `RC_CHANNELS` sample widens each channel's seen range; at the end, the
 * channels the pilot moved get a new `RCn_MIN`/`RCn_MAX`, and `RCn_TRIM`
 * takes the pulse at that moment (sticks centred, throttle low), as Mission
 * Planner and QGroundControl do. Channels that did not move keep their
 * values. Nothing is written here: the page shows the proposal and writes it
 * only after the pilot confirms, one parameter at a time.
 */

/** `RC_CHANNELS` is requested every 500 ms. */
export const RC_PERIOD_MS = 500

/** A channel must move this far to count as calibrated (a quarter of a 1000–2000 µs stick). */
export const MIN_SPAN_US = 250
/**
 * A stick trim further than this share of its range from the middle is shown
 * as a warning: roll, pitch and yaw are meant to be centred at Finish.
 */
export const OFF_CENTRE_SHARE = 0.1

export interface Seen {
  low_us: number
  high_us: number
  /** The latest valid pulse: the trim if capture ends now. */
  last_us: number
  /** The latest sample had a valid pulse; a channel that lost signal gets no trim. */
  live: boolean
}

export type CalibrationState =
  { phase: 'idle' } | { phase: 'capturing'; seen: (Seen | null)[] } | { phase: 'review'; proposal: Proposal }

export interface Range {
  min_us: number | null
  trim_us: number | null
  max_us: number | null
}

export interface ChannelProposal {
  /** 1-based channel number. */
  channel: number
  old: Range
  next: Range
}

export interface Proposal {
  /** Channels the pilot moved, with their new range. */
  changed: ChannelProposal[]
  /** Channels with a pulse that did not move far enough; their values stay. */
  unmoved: number[]
  /** Channels that moved but had no signal at Finish; their values stay. */
  lost: number[]
  /** Stick channels whose new trim is far from the middle of their range. */
  offCentre: number[]
  /** The parameter writes, in channel order, leaving out values that are already right. */
  writes: { name: string; value: number }[]
}

/** A pulse ArduPilot accepts (receivers send 0 or 65535 for a channel without signal). */
export function validPulse(us: number | null | undefined): us is number {
  return us !== null && us !== undefined && us > RC_LIMIT_MIN_US && us < RC_LIMIT_MAX_US
}

export const idle = (): CalibrationState => ({ phase: 'idle' })
export const startCapture = (): CalibrationState => ({ phase: 'capturing', seen: [] })

/** Widens each channel's range with one `RC_CHANNELS` sample. */
export function addSample(state: CalibrationState, channels_us: readonly number[]): CalibrationState {
  if (state.phase !== 'capturing') return state
  const seen = channels_us.map((us, i) => {
    const before = state.seen[i] ?? null
    if (!validPulse(us)) return before ? { ...before, live: false } : null
    return before
      ? {
          low_us: Math.min(before.low_us, us),
          high_us: Math.max(before.high_us, us),
          last_us: us,
          live: true,
        }
      : { low_us: us, high_us: us, last_us: us, live: true }
  })
  // Keep channels the receiver stopped reporting, as without signal.
  for (let i = channels_us.length; i < state.seen.length; i++) {
    const before = state.seen[i] ?? null
    seen[i] = before ? { ...before, live: false } : null
  }
  return { phase: 'capturing', seen }
}

export const moved = (s: Seen | null | undefined): s is Seen => !!s && s.high_us - s.low_us >= MIN_SPAN_US

/**
 * Ends capture with a proposal; `old` gives a channel's present `RCn_*`
 * values, `sticks` the channels meant to be centred at Finish (roll, pitch, yaw).
 */
export function finishCapture(
  state: CalibrationState,
  old: (channel: number) => Range,
  sticks: ReadonlySet<number> = new Set(),
): CalibrationState {
  if (state.phase !== 'capturing') return state
  const changed: ChannelProposal[] = []
  const unmoved: number[] = []
  const lost: number[] = []
  const offCentre: number[] = []
  const writes: Proposal['writes'] = []
  state.seen.forEach((s, i) => {
    const channel = i + 1
    if (!s) return
    if (!moved(s)) {
      unmoved.push(channel)
      return
    }
    if (!s.live) {
      lost.push(channel)
      return
    }
    const trim = Math.min(s.high_us, Math.max(s.low_us, s.last_us))
    const middle = (s.low_us + s.high_us) / 2
    if (sticks.has(channel) && Math.abs(trim - middle) > (s.high_us - s.low_us) * OFF_CENTRE_SHARE) {
      offCentre.push(channel)
    }
    const next: Range = { min_us: s.low_us, trim_us: trim, max_us: s.high_us }
    const before = old(channel)
    changed.push({ channel, old: before, next })
    const put = (suffix: 'MIN' | 'TRIM' | 'MAX', value: number, was: number | null) => {
      if (value !== was) writes.push({ name: `RC${channel}_${suffix}`, value })
    }
    put('MIN', s.low_us, before.min_us)
    put('TRIM', trim, before.trim_us)
    put('MAX', s.high_us, before.max_us)
  })
  return { phase: 'review', proposal: { changed, unmoved, lost, offCentre, writes } }
}

/**
 * Sends the writes one after another, stopping at the first failure so the
 * pilot sees exactly what was written. `write` resolves to an error or null.
 */
export async function writeAll<E>(
  writes: readonly { name: string; value: number }[],
  write: (name: string, value: number) => Promise<E | null>,
  onProgress: (done: number) => void = () => {},
): Promise<{ done: number; failed: { name: string; error: E } | null }> {
  for (let i = 0; i < writes.length; i++) {
    const w = writes[i]!
    const error = await write(w.name, w.value)
    if (error !== null) return { done: i, failed: { name: w.name, error } }
    onProgress(i + 1)
  }
  return { done: writes.length, failed: null }
}
