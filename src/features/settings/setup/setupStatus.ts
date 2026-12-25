import type { StatusMessage, VehicleClass } from '@/services/gcsApi'
import { lastAt } from '@/stores/messages'

// ---- pre-arm reasons --------------------------------------------------------

/** ArduPilot prefixes every pre-arm failure with this (`AP_Arming::check_failed`). */
const PREARM_PREFIX = 'PreArm: '
/**
 * ArduPilot sends all failing checks in one burst (every 30 s, or at once
 * after `RUN_PREARM_CHECKS`). Texts this close to the newest one belong to
 * the same burst.
 */
export const PREARM_BURST_MS = 3000

export interface PrearmReport {
  /** Wall-clock time of the burst (its newest text). */
  atUnixMs: number
  /** Reasons without the `PreArm: ` prefix, in the order they arrived. */
  reasons: string[]
}

/**
 * The vehicle's latest burst of `PreArm:` texts, or `null` if it sent none.
 * A check that is turned off still sends its text, as `DEBUG`
 * (`AP_Arming::check_failed`); it doesn't stop arming, so it isn't a reason.
 */
export function latestPrearmReport(
  messages: readonly StatusMessage[],
  systemId: number,
): PrearmReport | null {
  const prearm = messages.filter(
    (m) => m.system_id === systemId && m.severity !== 'debug' && m.text.startsWith(PREARM_PREFIX),
  )
  if (prearm.length === 0) return null
  const newest = Math.max(...prearm.map(lastAt))
  const burst = prearm
    .filter((m) => lastAt(m) >= newest - PREARM_BURST_MS)
    .sort((a, b) => lastAt(a) - lastAt(b))
  return {
    atUnixMs: newest,
    reasons: [...new Set(burst.map((m) => m.text.slice(PREARM_PREFIX.length).trim()))],
  }
}

// ---- flight-mode switch ------------------------------------------------------

/**
 * Upper PWM bound (exclusive) of positions 1…5 of ArduPilot's 6-position
 * mode switch; position 6 is everything from 1750 up
 * (`RC_Channel::read_6pos_switch`).
 */
export const MODE_SWITCH_BOUNDS_US = [1231, 1361, 1491, 1621, 1750] as const
/** ArduPilot ignores a mode channel at or beyond these limits (`RC_MIN_LIMIT_PWM`, `RC_MAX_LIMIT_PWM`). */
export const RC_LIMIT_MIN_US = 800
export const RC_LIMIT_MAX_US = 2200

/** 0-based switch position for a pulse width, or `null` when ArduPilot would ignore it. */
export function modeSwitchPosition(pwmUs: number | null | undefined): number | null {
  if (pwmUs === null || pwmUs === undefined || pwmUs <= RC_LIMIT_MIN_US || pwmUs >= RC_LIMIT_MAX_US)
    return null
  const index = MODE_SWITCH_BOUNDS_US.findIndex((bound) => pwmUs < bound)
  return index === -1 ? MODE_SWITCH_BOUNDS_US.length : index
}

/** The PWM range of a position, as `[from, to]` in µs; `null` ends are open. */
export function modeSwitchRange(position: number): [number | null, number | null] {
  const from = position === 0 ? null : MODE_SWITCH_BOUNDS_US[position - 1]
  const bound = MODE_SWITCH_BOUNDS_US[position]
  const to = bound === undefined ? null : bound - 1
  return [from ?? null, to]
}

export interface ModeParams {
  /** Parameter holding the mode channel number (0 = no mode switch). */
  channel: string
  /** Parameters holding the mode of positions 1…6. */
  slots: string[]
}

/** Copter and Plane use `FLTMODE_CH`/`FLTMODEn`, Rover and Boat `MODE_CH`/`MODEn`. */
export function modeParams(vehicleClass: VehicleClass | undefined): ModeParams | null {
  const six = (prefix: string) => [1, 2, 3, 4, 5, 6].map((n) => `${prefix}${n}`)
  switch (vehicleClass) {
    case 'copter':
    case 'plane':
    case 'quad_plane':
      return { channel: 'FLTMODE_CH', slots: six('FLTMODE') }
    case 'rover':
    case 'boat':
      return { channel: 'MODE_CH', slots: six('MODE') }
    default:
      return null
  }
}

// ---- RC channel roles --------------------------------------------------------

export type ChannelRole = 'roll' | 'pitch' | 'throttle' | 'yaw' | 'mode'

/** `RCMAP_*` parameters and the role they assign. */
const RCMAP: [string, ChannelRole][] = [
  ['RCMAP_ROLL', 'roll'],
  ['RCMAP_PITCH', 'pitch'],
  ['RCMAP_THROTTLE', 'throttle'],
  ['RCMAP_YAW', 'yaw'],
]

/**
 * Roles by 1-based channel number, from the vehicle's own parameters. A
 * parameter the vehicle does not have adds nothing, so nothing is guessed.
 */
export function channelRoles(
  value: (name: string) => number | null,
  vehicleClass: VehicleClass | undefined,
): Map<number, ChannelRole[]> {
  const roles = new Map<number, ChannelRole[]>()
  const add = (channel: number | null, role: ChannelRole) => {
    if (channel === null || !Number.isInteger(channel) || channel < 1) return
    roles.set(channel, [...(roles.get(channel) ?? []), role])
  }
  for (const [name, role] of RCMAP) add(value(name), role)
  const mode = modeParams(vehicleClass)
  if (mode) add(value(mode.channel), 'mode')
  return roles
}
