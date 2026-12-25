import { describe, expect, it } from 'vitest'
import { functionOfMotor, motorLayout, motorOfFunction, outputsOfMotors } from './motorLayout'
import { mappingProblem, probesOf, propose, reversal, type Answer } from './motorMapping'

const QUAD_X = motorLayout(1, 1)!
const params = (values: Record<string, number>) => (name: string) => values[name] ?? null
const functions = (...motors: number[]) =>
  Object.fromEntries(motors.map((m, i) => [`SERVO${i + 1}_FUNCTION`, m === 0 ? 0 : functionOfMotor(m)]))

/**
 * A pilot in front of a real frame: `wired[i]` is the motor output i + 1 is
 * really wired to; every motor turns the right way unless listed.
 */
function answersOf(
  values: Record<string, number>,
  wired: number[],
  wrongWay: number[] = [],
  silent: number[] = [],
): Answer[] {
  return probesOf(QUAD_X, outputsOfMotors(params(values))).map(({ output }) => {
    if (silent.includes(output)) return 'nothing'
    const place = wired[output - 1]!
    const right = QUAD_X.find((m) => m.motor === place)!.spin
    return { place, spin: wrongWay.includes(output) ? (right === 'cw' ? 'ccw' : 'cw') : right }
  })
}
const map = (values: Record<string, number>, answers: Answer[]) =>
  propose(QUAD_X, probesOf(QUAD_X, outputsOfMotors(params(values))), answers)

describe('functionOfMotor', () => {
  it('is the inverse of motorOfFunction for all twelve motors', () => {
    for (let motor = 1; motor <= 12; motor += 1) expect(motorOfFunction(functionOfMotor(motor))).toBe(motor)
  })
})

describe('mappingProblem', () => {
  it('needs every motor on exactly one output', () => {
    const of = (...motors: number[]) => mappingProblem(QUAD_X, outputsOfMotors(params(functions(...motors))))
    expect(of(1, 2, 3, 4)).toBeNull()
    expect(of(1, 2, 0, 4)).toEqual({ kind: 'missing', motor: 3 })
    expect(of(1, 2, 3, 4, 2)).toEqual({ kind: 'doubled', motor: 2, outputs: [2, 5] })
  })

  it('leaves out coaxial frames, whose pairs the picture cannot tell apart', () => {
    expect(mappingProblem(motorLayout(4, 1)!, new Map())).toEqual({ kind: 'coaxial' })
  })
})

describe('propose', () => {
  it('spins in test order and finds nothing to change on a good frame', () => {
    const values = functions(1, 2, 3, 4)
    expect(probesOf(QUAD_X, outputsOfMotors(params(values))).map((p) => p.output)).toEqual([1, 4, 2, 3])
    const result = map(values, answersOf(values, [1, 2, 3, 4]))
    expect(result.writes).toEqual([])
    expect(result.rows.every((r) => r.from === r.to && !r.wrongWay)).toBe(true)
  })

  it('fixes every possible wiring of four motors in one pass', () => {
    const all = [1, 2, 3, 4]
    const orders = all.flatMap((a) => all.flatMap((b) => all.flatMap((c) => all.map((d) => [a, b, c, d]))))
    const wirings = orders.filter((o) => new Set(o).size === 4)
    expect(wirings).toHaveLength(24)
    for (const start of wirings)
      for (const wired of wirings) {
        const values: Record<string, number> = functions(...start)
        for (const w of map(values, answersOf(values, wired)).writes) values[w.name] = w.value
        expect(values).toEqual(functions(...wired))
        expect(map(values, answersOf(values, wired)).writes).toEqual([])
      }
  })

  it('judges the direction by the place the motor really has', () => {
    // Outputs 1 and 3 swapped: place 1 turns ccw, place 3 cw. Both turn right for their place.
    const values = functions(1, 2, 3, 4)
    const result = map(values, answersOf(values, [3, 2, 1, 4], [2]))
    expect(result.rows.filter((r) => r.wrongWay).map((r) => r.output)).toEqual([2])
    expect(result.writes).toEqual([
      { name: 'SERVO1_FUNCTION', value: 35 },
      { name: 'SERVO3_FUNCTION', value: 33 },
    ])
  })

  it('exchanges others around a silent motor, but never takes its place', () => {
    const values = functions(1, 2, 3, 4)
    const apart = map(values, answersOf(values, [2, 1, 3, 4], [], [4]))
    expect(apart.stuck).toEqual([])
    expect(apart.writes).toHaveLength(2)
    expect(apart.rows[3]).toEqual({ output: 4, from: 4, to: null, wrongWay: false })
    const taken = map(values, answersOf(values, [4, 2, 3, 1], [], [4]))
    expect(taken.stuck).toEqual([4])
    expect(taken.writes).toEqual([])
  })
})

describe('reversal', () => {
  const DSHOT = { MOT_PWM_TYPE: 6, SERVO_DSHOT_ESC: 2, SERVO_BLH_RVMASK: 0 }
  it('flips the bits of the outputs, back again when they were set', () => {
    expect(reversal([1, 3], params(DSHOT))).toEqual({ name: 'SERVO_BLH_RVMASK', value: 0b101 })
    expect(reversal([1, 2], params({ ...DSHOT, SERVO_BLH_RVMASK: 0b101 }))?.value).toBe(0b110)
    expect(reversal([16], params(DSHOT))?.value).toBe(32768)
  })

  it('is not offered without DShot, an ESC type or the parameter, nor in 3D mode', () => {
    expect(reversal([], params(DSHOT))).toBeNull()
    expect(reversal([1], params({ ...DSHOT, MOT_PWM_TYPE: 0 }))).toBeNull()
    expect(reversal([1], params({ ...DSHOT, SERVO_DSHOT_ESC: 0 }))).toBeNull()
    expect(reversal([1], params({ MOT_PWM_TYPE: 6, SERVO_DSHOT_ESC: 2 }))).toBeNull()
    expect(reversal([1], params({ ...DSHOT, SERVO_BLH_3DMASK: 1 }))).toBeNull()
    expect(reversal([2], params({ ...DSHOT, SERVO_BLH_3DMASK: 1 }))).not.toBeNull()
  })
})
