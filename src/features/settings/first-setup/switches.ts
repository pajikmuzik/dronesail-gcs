import { validPulse } from '../fc/rcCalibration'
import type { WantedValue } from '../shared/reviewValues'

/**
 * Switches that arm and stop the motors, as pure functions (`RCn_OPTION`,
 * `RC_Channel::AUX_FUNC`, 4.7.1).
 */
type ParamOf = (name: string) => number | null

export const AuxFunction = {
  None: 0,
  MotorEstop: 31,
  ArmDisarm: 153,
  ArmDisarmAirMode: 154,
  /** Low = motors stopped, middle = only releases the stop, high = releases it and arms. */
  ArmEstop: 165,
} as const

export const ArmOptions: readonly number[] = [
  AuxFunction.ArmDisarm,
  AuxFunction.ArmDisarmAirMode,
  AuxFunction.ArmEstop,
]
export const EstopOptions: readonly number[] = [AuxFunction.MotorEstop, AuxFunction.ArmEstop]

const CHANNELS = Array.from({ length: 16 }, (_, i) => i + 1)

/** The channels that carry one of these functions. */
export const switchChannels = (param: ParamOf, options: readonly number[]): number[] =>
  CHANNELS.filter((n) => options.includes(param(`RC${n}_OPTION`) ?? AuxFunction.None))

/** Channels the sticks and the mode switch use; no switch function may sit there. */
export function reservedChannels(param: ParamOf): Set<number> {
  const names = ['RCMAP_ROLL', 'RCMAP_PITCH', 'RCMAP_THROTTLE', 'RCMAP_YAW', 'FLTMODE_CH']
  return new Set(names.map(param).filter((n): n is number => n !== null && n >= 1))
}

export interface AuxConflict {
  /** `duplicate`: one function on several channels; `reserved`: on a stick or the mode channel. */
  kind: 'duplicate' | 'reserved'
  channels: number[]
}
/** What ArduPilot refuses to arm with, or what would act on every stick move. */
export function auxConflicts(param: ParamOf): AuxConflict[] {
  const reserved = reservedChannels(param)
  const byOption = new Map<number, number[]>()
  for (const n of CHANNELS) {
    const option = param(`RC${n}_OPTION`) ?? AuxFunction.None
    if (option !== AuxFunction.None) byOption.set(option, [...(byOption.get(option) ?? []), n])
  }
  const used = [...byOption.values()]
  const conflicts: AuxConflict[] = used
    .filter((channels) => channels.length > 1)
    .map((channels) => ({ kind: 'duplicate', channels }))
  const onReserved = used.flat().filter((n) => reserved.has(n))
  if (onReserved.length > 0) conflicts.push({ kind: 'reserved', channels: onReserved.sort((a, b) => a - b) })
  return conflicts
}

/** `AUX_SWITCH_PWM_TRIGGER_LOW` and `_HIGH` (`RC_Channel.h`). */
const AUX_LOW_US = 1200
const AUX_HIGH_US = 1800
export type SwitchPosition = 'low' | 'middle' | 'high'
/** Where ArduPilot sees the switch; `null` without a valid pulse. */
export function switchPosition(us: number | null | undefined): SwitchPosition | null {
  if (!validPulse(us)) return null
  return us < AUX_LOW_US ? 'low' : us > AUX_HIGH_US ? 'high' : 'middle'
}

/** `ALLOW_SWITCH_REV`, bit 7 of `RC_OPTIONS`: `RCn_REVERSED` counts for switches too. */
const ALLOW_SWITCH_REV = 1 << 7
/** The position ArduPilot reads on `channel` (`RC_Channel::read_3pos_switch`). */
export function positionOnChannel(
  channel: number,
  us: number | null | undefined,
  param: (name: string) => number | null,
): SwitchPosition | null {
  const at = switchPosition(us)
  const reversed =
    param(`RC${channel}_REVERSED`) === 1 && ((param('RC_OPTIONS') ?? 0) & ALLOW_SWITCH_REV) !== 0
  if (!reversed || at === null || at === 'middle') return at
  return at === 'low' ? 'high' : 'low'
}

/** A switch moves by several hundred µs; stick noise and trims do not. */
export const MOVED_US = 300
/** The free channel that moved most since `before`, or `null` when none clearly did. */
export function movedChannel(
  before: readonly number[],
  now: readonly number[],
  reserved: ReadonlySet<number>,
): number | null {
  let best: { channel: number; by: number } | null = null
  now.forEach((us, i) => {
    const old = before[i]
    if (reserved.has(i + 1) || i >= CHANNELS.length || !validPulse(us) || !validPulse(old)) return
    const by = Math.abs(us - old)
    if (by >= MOVED_US && by > (best?.by ?? 0)) best = { channel: i + 1, by }
  })
  return (best as { channel: number } | null)?.channel ?? null
}

export interface SwitchChoice {
  arm: number | null
  estop: number | null
}
/**
 * `RCn_OPTION` values for the chosen channels. The same functions elsewhere
 * are cleared; a role that is not chosen (`null`) stays where it is, also
 * when it shares a switch with the other one.
 */
export function switchValues(choice: SwitchChoice, param: ParamOf): WantedValue[] {
  const arms = choice.arm === null ? switchChannels(param, ArmOptions) : [choice.arm]
  const stops = choice.estop === null ? switchChannels(param, EstopOptions) : [choice.estop]
  const touched = new Set([choice.arm, choice.estop].filter((n): n is number => n !== null))
  if (choice.arm !== null) switchChannels(param, ArmOptions).forEach((n) => touched.add(n))
  if (choice.estop !== null) switchChannels(param, EstopOptions).forEach((n) => touched.add(n))
  return [...touched]
    .sort((a, b) => a - b)
    .map((n) => {
      const both = arms.includes(n) && stops.includes(n)
      const value = both
        ? AuxFunction.ArmEstop
        : arms.includes(n)
          ? AuxFunction.ArmDisarm
          : stops.includes(n)
            ? AuxFunction.MotorEstop
            : AuxFunction.None
      return { name: `RC${n}_OPTION`, value }
    })
}
