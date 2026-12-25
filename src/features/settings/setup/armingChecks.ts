import { hasBit } from '../parameters/paramView'

/**
 * ArduPilot's arming checks by bit (`AP_Arming::Check` in `AP_Arming.h`).
 * The names and what each one looks at are in `setup.arming.checks`.
 */
export const ARMING_CHECKS = [
  { bit: 1, key: 'baro' },
  { bit: 2, key: 'compass' },
  { bit: 3, key: 'gps' },
  { bit: 4, key: 'ins' },
  { bit: 5, key: 'parameters' },
  { bit: 6, key: 'rc' },
  { bit: 7, key: 'voltage' },
  { bit: 8, key: 'battery' },
  { bit: 9, key: 'airspeed' },
  { bit: 10, key: 'logging' },
  { bit: 11, key: 'switch' },
  { bit: 12, key: 'gpsConfig' },
  { bit: 13, key: 'system' },
  { bit: 14, key: 'mission' },
  { bit: 15, key: 'rangefinder' },
  { bit: 16, key: 'camera' },
  { bit: 17, key: 'auxAuth' },
  { bit: 18, key: 'vision' },
  { bit: 19, key: 'fft' },
  { bit: 20, key: 'osd' },
] as const

/**
 * Two parameters hold the checks, with opposite meanings, so they are not
 * aliases of each other (`paramAliases`): 4.7 replaced `ARMING_CHECK` (a set
 * bit runs the check) by `ARMING_SKIPCHK` (a set bit skips it), see
 * `AP_Arming::init`.
 */
export const SKIP_PARAM = 'ARMING_SKIPCHK'
export const RUN_PARAM = 'ARMING_CHECK'
export type ArmingParam = typeof SKIP_PARAM | typeof RUN_PARAM

/** `ARMING_SKIPCHK`: skips every check, also ones that later firmware adds. */
const SKIP_ALL = -1
const SKIP_NONE = 0
/** `ARMING_CHECK` bit 0: every check runs, whatever the other bits say. */
const RUN_ALL_BIT = 0
const RUN_ALL = 1
const RUN_NONE = 0

const BITS = ARMING_CHECKS.map((c) => c.bit)
const mask = (bits: readonly number[]) => bits.reduce((sum, bit) => sum + 2 ** bit, 0)

/** The bits of the checks this value turns off. */
export function skippedChecks(param: ArmingParam, value: number): Set<number> {
  if (param === SKIP_PARAM) return new Set(BITS.filter((bit) => hasBit(value, bit)))
  return new Set(hasBit(value, RUN_ALL_BIT) ? [] : BITS.filter((bit) => !hasBit(value, bit)))
}

/** The value that turns off exactly these checks. */
export function valueSkipping(param: ArmingParam, skipped: ReadonlySet<number>): number {
  const off = BITS.filter((bit) => skipped.has(bit))
  if (off.length === 0) return param === SKIP_PARAM ? SKIP_NONE : RUN_ALL
  if (off.length === BITS.length) return param === SKIP_PARAM ? SKIP_ALL : RUN_NONE
  return param === SKIP_PARAM ? mask(off) : mask(BITS.filter((bit) => !skipped.has(bit)))
}

/** Every check off. */
export const allChecks = (): Set<number> => new Set(BITS)
