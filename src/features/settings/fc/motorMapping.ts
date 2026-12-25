import { OUTPUTS, functionOfMotor, type MotorPosition, type Spin } from './motorLayout'

/**
 * Guided motor mapping (ADR 0011) as pure functions. The vehicle spins the
 * motors in test order; for each, the pilot says where it spun and which way
 * it turned. From that comes the motor each output really drives. Nothing is
 * written here.
 */

/** How long one press spins a motor. */
export const PROBE_MS = 2000
export const DEFAULT_PROBE_PCT = 8
export const MIN_PROBE_PCT = 3
export const MAX_PROBE_PCT = 20
/** The vehicle re-reads the output functions once a second (`Copter::one_hz_loop`). */
export const APPLY_WAIT_MS = 1500

/** One motor to spin: what the vehicle believes. */
export interface Probe {
  testOrder: number
  motor: number
  output: number
}
/** Where it really spun (the motor number of that place) and how; or that nothing did. */
export type Answer = { place: number; spin: Spin } | 'nothing'

export type MappingProblem =
  | { kind: 'coaxial' }
  | { kind: 'missing'; motor: number }
  | { kind: 'doubled'; motor: number; outputs: number[] }

/** Why this vehicle cannot be mapped, or null. */
export function mappingProblem(
  layout: readonly MotorPosition[],
  outputs: ReadonlyMap<number, number[]>,
): MappingProblem | null {
  if (layout.some((m) => m.pair !== null)) return { kind: 'coaxial' }
  for (const { motor } of layout) {
    const on = outputs.get(motor) ?? []
    if (on.length === 0) return { kind: 'missing', motor }
    if (on.length > 1) return { kind: 'doubled', motor, outputs: on }
  }
  return null
}

/** The motors to spin, in test order. Only for a layout without a [`mappingProblem`]. */
export function probesOf(layout: readonly MotorPosition[], outputs: ReadonlyMap<number, number[]>): Probe[] {
  return [...layout]
    .sort((a, b) => a.testOrder - b.testOrder)
    .map((m) => ({ testOrder: m.testOrder, motor: m.motor, output: outputs.get(m.motor)![0]! }))
}

export interface MappingRow {
  output: number
  /** The motor the vehicle drives on it now. */
  from: number
  /** The motor it really is; null when it did not spin. */
  to: number | null
  wrongWay: boolean
}
export interface Mapping {
  /** One per output, in output order. */
  rows: MappingRow[]
  /**
   * Motors whose place was taken by another one but that did not spin
   * themselves: exchanging would leave them without an output.
   */
  stuck: number[]
  /** `SERVOn_FUNCTION` for every output that changes; empty while something is stuck. */
  writes: { name: string; value: number }[]
}

export function propose(
  layout: readonly MotorPosition[],
  probes: readonly Probe[],
  answers: readonly Answer[],
): Mapping {
  const rows = probes
    .map((probe, i): MappingRow => {
      const answer = answers[i] ?? 'nothing'
      if (answer === 'nothing') return { output: probe.output, from: probe.motor, to: null, wrongWay: false }
      const expected = layout.find((m) => m.motor === answer.place)?.spin
      return {
        output: probe.output,
        from: probe.motor,
        to: answer.place,
        wrongWay: expected !== answer.spin,
      }
    })
    .sort((a, b) => a.output - b.output)
  const spun = new Set(rows.filter((r) => r.to !== null).map((r) => r.from))
  const stuck = rows.flatMap((r) => (r.to !== null && !spun.has(r.to) ? [r.to] : [])).sort((a, b) => a - b)
  const writes =
    stuck.length > 0
      ? []
      : rows.flatMap((r) =>
          r.to !== null && r.to !== r.from
            ? [{ name: `SERVO${r.output}_FUNCTION`, value: functionOfMotor(r.to) }]
            : [],
        )
  return { rows, stuck, writes }
}

/** Read by the vehicle only at boot: until then it does not do what they say. */
export const NEEDS_REBOOT: readonly string[] = [
  'SERVO_BLH_RVMASK',
  'SERVO_BLH_3DMASK',
  'SERVO_DSHOT_ESC',
  'MOT_PWM_TYPE',
  'FRAME_CLASS',
  'FRAME_TYPE',
]
/** Everything a mapping is worked out from. */
export const MAPPING_PARAMS: readonly string[] = [
  ...NEEDS_REBOOT,
  ...Array.from({ length: OUTPUTS }, (_, i) => `SERVO${i + 1}_FUNCTION`),
]

const REVERSED_MASK = 'SERVO_BLH_RVMASK'
/** `MOT_PWM_TYPE` DShot150 … DShot1200. */
const DSHOT_TYPES: readonly (number | null)[] = [4, 5, 6, 7]
const bit = (output: number) => 2 ** (output - 1)
const has = (mask: number, output: number) => Math.floor(mask / bit(output)) % 2 === 1

/**
 * The write that makes the autopilot reverse these outputs, or null when it
 * cannot for all of them (no DShot, no ESC type, or 3D mode, where "reversed"
 * means something else). An output reversed already is turned back.
 */
export function reversal(
  outputs: readonly number[],
  param: (name: string) => number | null,
): { name: string; value: number } | null {
  const mask = param(REVERSED_MASK)
  if (outputs.length === 0 || mask === null || !DSHOT_TYPES.includes(param('MOT_PWM_TYPE'))) return null
  if ((param('SERVO_DSHOT_ESC') ?? 0) === 0) return null
  const both = param('SERVO_BLH_3DMASK') ?? 0
  if (outputs.some((o) => has(both, o))) return null
  return {
    name: REVERSED_MASK,
    value: outputs.reduce((m, o) => (has(m, o) ? m - bit(o) : m + bit(o)), mask),
  }
}
