import type { Param } from '@/services/paramsApi'
import { sameValue } from '../parameters/paramView'

/** How the two axes are named: gains and filters by `RLL`/`PIT`, limits by `R`/`P`. */
const TWINS: readonly { axis: RegExp; twin: string; of: 'roll' | 'pitch' }[] = [
  { axis: /^(ATC_(?:RAT|ANG)_)RLL_/, twin: '$1PIT_', of: 'pitch' },
  { axis: /^(ATC_(?:RAT|ANG)_)PIT_/, twin: '$1RLL_', of: 'roll' },
  { axis: /^(ATC_(?:ACC|ACCEL|RATE)_)R_MAX$/, twin: '$1P_MAX', of: 'pitch' },
  { axis: /^(ATC_(?:ACC|ACCEL|RATE)_)P_MAX$/, twin: '$1R_MAX', of: 'roll' },
]

/** The same setting of the other axis; `null` for a parameter that is not a roll or pitch one. */
export function rollPitchTwin(name: string): string | null {
  const rule = TWINS.find((t) => t.axis.test(name))
  return rule ? name.replace(rule.axis, rule.twin) : null
}

/** The axis that `rollPitchTwin(name)` belongs to. */
export function twinAxis(name: string): 'roll' | 'pitch' | null {
  return TWINS.find((t) => t.axis.test(name))?.of ?? null
}

/** The roll settings (`names`) that pitch holds with another value. */
export function rollPitchDifferences(params: readonly Param[], names: readonly string[]): string[] {
  const byName = new Map(params.map((p) => [p.name, p]))
  return names.filter((name) => {
    const roll = byName.get(name)
    const pitch = byName.get(rollPitchTwin(name) ?? '')
    return !!roll && !!pitch && roll.value !== null && !sameValue(roll.value, pitch)
  })
}
