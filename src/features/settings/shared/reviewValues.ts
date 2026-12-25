import type { Param } from '@/services/paramsApi'
import { sameValue } from '../parameters/paramView'
import { resolveParam } from './paramAliases'
import type { Review } from './useReviewedWrites'

export interface WantedValue {
  /** The parameter's newest name; the vehicle's own name is used. */
  name: string
  value: number
}

/** Compares wanted values with the vehicle's: what would change, what is right, what it does not have. */
export function reviewValues(wanted: readonly WantedValue[], params: readonly Param[]): Review {
  const byName = new Map(params.map((p) => [p.name, p]))
  const rows = []
  const missing = []
  let same = 0
  for (const { name, value } of wanted) {
    const own = resolveParam(name, (n) => byName.has(n))
    const param = own === null ? undefined : byName.get(own)
    if (!param) missing.push(name)
    else if (sameValue(value, param)) same += 1
    else rows.push({ name: param.name, param, value })
  }
  return { rows, same, missing }
}
