import type { WantedValue } from '../shared/reviewValues'
import { AuxFunction, switchChannels, type SwitchPosition } from './switches'

/**
 * ArduPilot's QuickTune script on a Copter, as pure functions
 * (`libraries/AP_Scripting/applets/VTOL-quicktune.lua`, 4.5 to 4.7).
 */
type ParamOf = (name: string) => number | null

/** `QUIK_RC_FUNC` when the script does not run yet: Scripting1. */
const DEFAULT_FUNCTION = 300
/** `OPTIONS_TWO_POSITION`, bit 0 of `QUIK_OPTIONS`. */
const TWO_POSITION = 1
/** Seconds after the tune until a two-position switch saves it; the script's own default is never. */
const AUTO_SAVE_S = 10
const LOITER = 5
const FLIGHT_MODES = [1, 2, 3, 4, 5, 6]

export type SwitchKind = 'three' | 'two'

export const tuneFunction = (param: ParamOf) => param('QUIK_RC_FUNC') ?? DEFAULT_FUNCTION
export const tuneChannels = (param: ParamOf) => switchChannels(param, [tuneFunction(param)])
export const switchKind = (param: ParamOf): SwitchKind =>
  ((param('QUIK_OPTIONS') ?? 0) & TWO_POSITION) !== 0 ? 'two' : 'three'
/** A two-position switch has no position that saves, so without this time a tune is always lost. */
export const neverSaves = (param: ParamOf) =>
  switchKind(param) === 'two' && !((param('QUIK_AUTO_SAVE') ?? 0) > 0)
export const loiterOnSwitch = (param: ParamOf) => FLIGHT_MODES.some((n) => param(`FLTMODE${n}`) === LOITER)

/**
 * Position hold needs a GPS and something that gives the heading: a compass,
 * or `EK3_SRC1_YAW` set to another source (0 = none, 1 = compass).
 */
export function canHoldPosition(param: ParamOf): boolean {
  if (param('GPS1_TYPE') === 0) return false
  return param('COMPASS_ENABLE') !== 0 || (param('EK3_SRC1_YAW') ?? 0) > 1
}

/** What the script does at a switch position (`update()`), with the time to save the drone has now. */
export type SwitchEffect = 'revert' | 'tune' | 'save' | 'tuneAndSave' | 'tuneNeverSave' | 'nothing'
export function switchEffect(kind: SwitchKind, at: SwitchPosition, param: ParamOf): SwitchEffect {
  if (at === 'low') return 'revert'
  if (kind === 'two') {
    if (at !== 'high') return 'nothing'
    return neverSaves(param) ? 'tuneNeverSave' : 'tuneAndSave'
  }
  if (at === 'high') return 'save'
  return (param('QUIK_AUTO_SAVE') ?? 0) > 0 ? 'tuneAndSave' : 'tune'
}

/** Channels that do something else already. */
export const otherFunctions = (param: ParamOf): number[] =>
  Array.from({ length: 16 }, (_, i) => i + 1).filter((n) => {
    const option = param(`RC${n}_OPTION`) ?? AuxFunction.None
    return option !== AuxFunction.None && option !== tuneFunction(param)
  })

/** The switch on `channel` and nowhere else, and how the script reads it. */
export function tuneSwitchValues(channel: number, kind: SwitchKind, param: ParamOf): WantedValue[] {
  const options = param('QUIK_OPTIONS') ?? 0
  const values = [
    ...tuneChannels(param)
      .filter((n) => n !== channel)
      .map((n) => ({ name: `RC${n}_OPTION`, value: AuxFunction.None as number })),
    { name: `RC${channel}_OPTION`, value: tuneFunction(param) },
    { name: 'QUIK_OPTIONS', value: kind === 'two' ? options | TWO_POSITION : options & ~TWO_POSITION },
  ]
  // The script saves by itself with either kind, and with three positions the pilot decides.
  const savesItself = (param('QUIK_AUTO_SAVE') ?? 0) > 0
  if (kind === 'two' && !savesItself) values.push({ name: 'QUIK_AUTO_SAVE', value: AUTO_SAVE_S })
  if (kind === 'three' && savesItself) values.push({ name: 'QUIK_AUTO_SAVE', value: 0 })
  return values
}
