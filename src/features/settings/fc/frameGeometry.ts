/**
 * Shapes for the frame pictures on Flight Controller › Frame Type, by
 * ArduCopter `FRAME_CLASS` and `FRAME_TYPE` (codes from the 4.7.1 metadata).
 * Only the outline of the frame: arms and rotors, front at the top. Motor
 * order and spin direction belong to the Motors page (M4.R4).
 */

/** `FRAME_CLASS` values (ArduCopter `AP_Motors::motor_frame_class`). */
export const FrameClass = {
  Undefined: 0,
  Quad: 1,
  Hexa: 2,
  Octa: 3,
  OctaQuad: 4,
  Y6: 5,
  Heli: 6,
  Tri: 7,
  Single: 8,
  Coax: 9,
  Bi: 10,
  HeliDual: 11,
  DodecaHexa: 12,
  HeliQuad: 13,
  Deca: 14,
} as const

/** `FRAME_TYPE` values (`AP_Motors::motor_frame_type`). */
export const FrameType = {
  Plus: 0,
  X: 1,
  V: 2,
  H: 3,
  VTail: 4,
  ATail: 5,
  Y6B: 10,
  Y6F: 11,
  BetaFlightX: 12,
  DjiX: 13,
  ClockwiseX: 14,
  I: 15,
  BetaFlightXReversed: 18,
  Y4: 19,
} as const

/**
 * Classes whose motors are laid out by `FRAME_TYPE`: the ones ArduCopter
 * builds with `AP_MotorsMatrix`. Tri, single, coax, bicopter and helicopters
 * ignore it (metadata: "Not used for Tri or Traditional Helicopters").
 */
export const USES_FRAME_TYPE: ReadonlySet<number> = new Set([
  FrameClass.Quad,
  FrameClass.Hexa,
  FrameClass.Octa,
  FrameClass.OctaQuad,
  FrameClass.Y6,
  FrameClass.DodecaHexa,
  FrameClass.Deca,
])

export interface Rotor {
  /** Position on the unit circle: x right, y forward. */
  x: number
  y: number
  /** Two rotors stacked on one arm. */
  coax: boolean
}

export type FrameShape =
  { kind: 'rotors'; rotors: Rotor[]; body: 'none' | 'h' | 'i' } | { kind: 'heli'; discs: 1 | 2 }

const rad = (deg: number) => (deg * Math.PI) / 180
/** Rotors at compass angles (0° = front, clockwise). */
const at = (angles: readonly number[], coax = false): Rotor[] =>
  angles.map((a) => ({ x: Math.sin(rad(a)), y: Math.cos(rad(a)), coax }))
const ring = (count: number, offset: number) =>
  Array.from({ length: count }, (_, i) => offset + (360 / count) * i)

/** Arm counts of the round matrix frames, and whether each arm carries two rotors. */
const ARMS: Partial<Record<number, { count: number; coax: boolean }>> = {
  [FrameClass.Quad]: { count: 4, coax: false },
  [FrameClass.Hexa]: { count: 6, coax: false },
  [FrameClass.Octa]: { count: 8, coax: false },
  [FrameClass.OctaQuad]: { count: 4, coax: true },
  [FrameClass.DodecaHexa]: { count: 6, coax: true },
  [FrameClass.Deca]: { count: 10, coax: false },
  [FrameClass.HeliQuad]: { count: 4, coax: false },
}

/** The outline for a class and type; `null` when there is no fixed picture (undefined, scripting). */
export function frameShape(frameClass: number, frameType: number | null): FrameShape | null {
  switch (frameClass) {
    case FrameClass.Heli:
      return { kind: 'heli', discs: 1 }
    case FrameClass.HeliDual:
      return { kind: 'heli', discs: 2 }
    case FrameClass.Tri:
      return { kind: 'rotors', rotors: at([-60, 60, 180]), body: 'none' }
    case FrameClass.Bi:
      return { kind: 'rotors', rotors: at([-90, 90]), body: 'none' }
    case FrameClass.Single:
    case FrameClass.Coax:
      return {
        kind: 'rotors',
        rotors: [{ x: 0, y: 0, coax: frameClass === FrameClass.Coax }],
        body: 'none',
      }
    case FrameClass.Y6:
      return { kind: 'rotors', rotors: at([-60, 60, 180], true), body: 'none' }
  }
  const arms = ARMS[frameClass]
  if (!arms) return null
  const { count, coax } = arms
  const half = 180 / count
  if (count === 4) {
    switch (frameType) {
      case FrameType.Plus:
        return { kind: 'rotors', rotors: at(ring(4, 0), coax), body: 'none' }
      case FrameType.V:
        return { kind: 'rotors', rotors: at([-60, 60, -150, 150], coax), body: 'none' }
      case FrameType.VTail:
      case FrameType.ATail:
        return { kind: 'rotors', rotors: at([-50, 50, -165, 165], coax), body: 'none' }
      case FrameType.Y4:
        return {
          kind: 'rotors',
          rotors: [...at([-50, 50], coax), ...at([180], true)],
          body: 'none',
        }
    }
  }
  const offset = frameType === FrameType.Plus ? 0 : half
  const body = frameType === FrameType.H ? 'h' : frameType === FrameType.I ? 'i' : 'none'
  return { kind: 'rotors', rotors: at(ring(count, offset), coax), body }
}
