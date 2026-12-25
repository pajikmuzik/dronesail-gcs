import type { WantedValue } from '../shared/reviewValues'

/**
 * Failsafes for the first flight (ADR 0029): every one lands. The codes
 * differ per parameter (see `failsafeEffect.ts`).
 */
export interface Failsafe {
  name: string
  id: 'radio' | 'gcs' | 'batteryLow' | 'batteryCritical' | 'ekf'
  /** Values that land; the first one is what the guide proposes. */
  land: readonly number[]
  /** Off is not acceptable for a first flight. */
  required: boolean
}

export const FAILSAFES: readonly Failsafe[] = [
  { name: 'FS_THR_ENABLE', id: 'radio', land: [3], required: true },
  { name: 'FS_GCS_ENABLE', id: 'gcs', land: [5], required: false },
  { name: 'BATT_FS_LOW_ACT', id: 'batteryLow', land: [1], required: true },
  { name: 'BATT_FS_CRT_ACT', id: 'batteryCritical', land: [1], required: true },
  // 1 = Land from modes that need a position (the default), 3 = from all modes.
  { name: 'FS_EKF_ACTION', id: 'ekf', land: [1, 3], required: true },
]

export const FAILSAFE_OPTIONS = 'FS_OPTIONS'
/** Bits that make the drone fly on instead of acting (`FailsafeOption` in `ArduCopter/Copter.h`, `events.cpp`). */
const RC_CONTINUE_IF_AUTO = 1
const GCS_CONTINUE_IF_AUTO = 2
const RC_CONTINUE_IF_GUIDED_OR_FOLLOW = 4
/** On by default: no ground station failsafe in modes the pilot flies. */
const GCS_CONTINUE_IF_PILOT_CONTROL = 16
const FLY_ON = RC_CONTINUE_IF_AUTO | GCS_CONTINUE_IF_AUTO | RC_CONTINUE_IF_GUIDED_OR_FOLLOW
const has = (options: number | null, bit: number) => ((options ?? 0) & bit) !== 0

/** Which text says what losing the radio does. */
export function radioEffect(options: number | null) {
  const auto = has(options, RC_CONTINUE_IF_AUTO)
  const guided = has(options, RC_CONTINUE_IF_GUIDED_OR_FOLLOW)
  if (auto && guided) return 'radioNotAutoGuided'
  return auto ? 'radioNotAuto' : guided ? 'radioNotGuided' : 'radio'
}

/** Which text says what losing the ground station does; unknown options count as the default. */
export function gcsEffect(options: number | null) {
  const pilotFliesOn = options === null || has(options, GCS_CONTINUE_IF_PILOT_CONTROL)
  if (has(options, GCS_CONTINUE_IF_AUTO)) return pilotFliesOn ? 'gcsRarely' : 'gcsNotAuto'
  return pilotFliesOn ? 'gcsAuto' : 'gcsAlways'
}

/** An option beyond the default keeps the drone flying where a failsafe should land it. */
export const fliesOn = (options: number | null) => has(options, FLY_ON)

/**
 * What to write, keeping a value that already lands. `FS_OPTIONS` is a
 * choice, not a proposal: the review offers it unticked. One choice at a
 * time: first the options that make the drone fly on are cleared; without
 * them, the one for modes the pilot flies.
 */
export function landValues(param: (name: string) => number | null): WantedValue[] {
  const values = FAILSAFES.map(({ name, land }) => {
    const now = param(name)
    return { name, value: now !== null && land.includes(now) ? now : land[0]! }
  })
  const options = param(FAILSAFE_OPTIONS)
  if (options !== null)
    values.push({
      name: FAILSAFE_OPTIONS,
      value: options & ~(fliesOn(options) ? FLY_ON : GCS_CONTINUE_IF_PILOT_CONTROL),
    })
  return values
}
