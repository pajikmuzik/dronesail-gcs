/**
 * Where each motor of a multicopter sits, which way its propeller spins and
 * in which order the motor test runs it: ArduPilot `AP_MotorsMatrix.cpp`
 * (master, 2026-12) `setup_quad_matrix`, `setup_hexa_matrix`,
 * `setup_octa_matrix`, `setup_octaquad_matrix`, `setup_y6_matrix`.
 *
 * Each table lists the motors in output-function order (Motor 1 first) as
 * `[angle, spin, test order]`: the angle in degrees from the front,
 * clockwise; the spin from the yaw factor (`AP_MOTORS_MATRIX_YAW_FACTOR_CCW`
 * = +1 is counter-clockwise seen from above, as in the ArduPilot frame
 * diagrams); the test order is the motor test's sequence number (1 = motor A).
 */
import { FrameClass, FrameType } from './frameGeometry'

export type Spin = 'cw' | 'ccw'

export interface MotorPosition {
  /** Output function Motor n (`SERVOx_FUNCTION` = Motor n). */
  motor: number
  /** Motor test sequence number: 1 = A, 2 = B … */
  testOrder: number
  spin: Spin
  /** Unit circle, x right, y forward. */
  x: number
  y: number
  /**
   * Coaxial frames: first (0) or second (1) of the two motors on this arm,
   * in output order. Which one is the top motor is not stated here.
   */
  pair: 0 | 1 | null
}

type Row = readonly [angle: number, spin: Spin, testOrder: number]

const QUAD: Partial<Record<number, readonly Row[]>> = {
  [FrameType.Plus]: [
    [90, 'ccw', 2],
    [-90, 'ccw', 4],
    [0, 'cw', 1],
    [180, 'cw', 3],
  ],
  [FrameType.X]: [
    [45, 'ccw', 1],
    [-135, 'ccw', 3],
    [-45, 'cw', 4],
    [135, 'cw', 2],
  ],
  // V uses uneven yaw factors (±0.7981, ±1); only their sign matters here.
  [FrameType.V]: [
    [45, 'ccw', 1],
    [-135, 'ccw', 3],
    [-45, 'cw', 4],
    [135, 'cw', 2],
  ],
  // "Same as X but motors spin in opposite directions."
  [FrameType.H]: [
    [45, 'cw', 1],
    [-135, 'cw', 3],
    [-45, 'ccw', 4],
    [135, 'ccw', 2],
  ],
}

const HEXA: Partial<Record<number, readonly Row[]>> = {
  [FrameType.Plus]: [
    [0, 'cw', 1],
    [180, 'ccw', 4],
    [-120, 'cw', 5],
    [60, 'ccw', 2],
    [-60, 'ccw', 6],
    [120, 'cw', 3],
  ],
  [FrameType.X]: [
    [90, 'cw', 2],
    [-90, 'ccw', 5],
    [-30, 'cw', 6],
    [150, 'ccw', 3],
    [30, 'ccw', 1],
    [-150, 'cw', 4],
  ],
}

const OCTA: Partial<Record<number, readonly Row[]>> = {
  [FrameType.Plus]: [
    [0, 'cw', 1],
    [180, 'cw', 5],
    [45, 'ccw', 2],
    [135, 'ccw', 4],
    [-45, 'ccw', 8],
    [-135, 'ccw', 6],
    [-90, 'cw', 7],
    [90, 'cw', 3],
  ],
  [FrameType.X]: [
    [22.5, 'cw', 1],
    [-157.5, 'cw', 5],
    [67.5, 'ccw', 2],
    [157.5, 'ccw', 4],
    [-22.5, 'ccw', 8],
    [-112.5, 'ccw', 6],
    [-67.5, 'cw', 7],
    [112.5, 'cw', 3],
  ],
}

const OCTAQUAD: Partial<Record<number, readonly Row[]>> = {
  [FrameType.Plus]: [
    [0, 'ccw', 1],
    [-90, 'cw', 7],
    [180, 'ccw', 5],
    [90, 'cw', 3],
    [-90, 'ccw', 8],
    [0, 'cw', 2],
    [90, 'ccw', 4],
    [180, 'cw', 6],
  ],
  [FrameType.X]: [
    [45, 'ccw', 1],
    [-45, 'cw', 7],
    [-135, 'ccw', 5],
    [135, 'cw', 3],
    [-45, 'ccw', 8],
    [45, 'cw', 2],
    [135, 'ccw', 4],
    [-135, 'cw', 6],
  ],
}

/**
 * Y6, ArduPilot's default layout (`setup_y6_matrix`, given as roll and pitch
 * factors): right front, left front and rear arms, two motors on each.
 */
const Y6_DEFAULT: readonly Row[] = [
  [60, 'ccw', 2],
  [-60, 'cw', 5],
  [-60, 'ccw', 6],
  [180, 'cw', 4],
  [60, 'cw', 1],
  [180, 'ccw', 3],
]

/** Y6B: both motors of an arm follow each other, clockwise on top. */
const Y6B: readonly Row[] = [
  [60, 'cw', 1],
  [60, 'ccw', 2],
  [180, 'cw', 3],
  [180, 'ccw', 4],
  [-60, 'cw', 5],
  [-60, 'ccw', 6],
]
/** Y6F, the FireFly Y6. */
const Y6F: readonly Row[] = [
  [180, 'ccw', 3],
  [60, 'ccw', 1],
  [-60, 'ccw', 5],
  [180, 'cw', 4],
  [60, 'cw', 2],
  [-60, 'cw', 6],
]
/** Every type but these two flies the default layout. */
const y6 = (frameType: number | null) =>
  frameType === FrameType.Y6B ? Y6B : frameType === FrameType.Y6F ? Y6F : Y6_DEFAULT

const TABLES: Partial<Record<number, Partial<Record<number, readonly Row[]>>>> = {
  [FrameClass.Quad]: QUAD,
  [FrameClass.Hexa]: HEXA,
  [FrameClass.Octa]: OCTA,
  [FrameClass.OctaQuad]: OCTAQUAD,
}

const rad = (deg: number) => (deg * Math.PI) / 180

/**
 * The motors of a frame, in output-function order; `null` for a frame
 * without a table here (other types, tri, helicopters, scripting).
 */
export function motorLayout(frameClass: number | null, frameType: number | null): MotorPosition[] | null {
  if (frameClass === null) return null
  const rows =
    frameClass === FrameClass.Y6
      ? y6(frameType)
      : frameType === null
        ? undefined
        : TABLES[frameClass]?.[frameType]
  if (!rows) return null
  const stacked = frameClass === FrameClass.OctaQuad || frameClass === FrameClass.Y6
  return rows.map(([angle, spin, testOrder], i) => ({
    motor: i + 1,
    testOrder,
    spin,
    x: Math.sin(rad(angle)),
    y: Math.cos(rad(angle)),
    pair: stacked ? (rows.slice(0, i).some(([a]) => a === angle) ? 1 : 0) : null,
  }))
}

/** Motor test letter for a sequence number: 1 → A. */
export const testLetter = (testOrder: number) => String.fromCharCode(64 + testOrder)

/**
 * `SERVOx_FUNCTION` codes of Motor 1–12 (`SRV_Channel::k_motor1`…`k_motor8`
 * = 33–40, `k_motor9`…`k_motor12` = 82–85).
 */
export function motorOfFunction(fn: number | null): number | null {
  if (fn === null) return null
  if (fn >= 33 && fn <= 40) return fn - 32
  if (fn >= 82 && fn <= 85) return fn - 73
  return null
}

/** The `SERVOx_FUNCTION` code of Motor n (1–12). */
export const functionOfMotor = (motor: number) => (motor <= 8 ? motor + 32 : motor + 73)

/** ArduPilot has outputs 1–16 here (`SERVO1_FUNCTION` … `SERVO16_FUNCTION`). */
export const OUTPUTS = 16

/** The outputs (1-based) carrying each Motor n. */
export function outputsOfMotors(param: (name: string) => number | null): Map<number, number[]> {
  const map = new Map<number, number[]>()
  for (let output = 1; output <= OUTPUTS; output += 1) {
    const motor = motorOfFunction(param(`SERVO${output}_FUNCTION`))
    if (motor !== null) map.set(motor, [...(map.get(motor) ?? []), output])
  }
  return map
}
