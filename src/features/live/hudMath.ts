/**
 * HUD geometry. Pure functions, unit-tested.
 *
 * Conventions (MAVLink `ATTITUDE`, aircraft body frame):
 * - roll > 0: right wing down → the horizon turns counter-clockwise on screen;
 * - pitch > 0: nose up → the horizon moves down;
 * - yaw 0 = north, clockwise positive.
 */

export const RAD_TO_DEG = 180 / Math.PI

export interface AttitudeAngles {
  roll: number
  pitch: number
  yaw: number
}

/** 0 ≤ deg < 360. */
export function wrap360(deg: number): number {
  return ((deg % 360) + 360) % 360
}

/** −180 < deg ≤ 180. */
export function wrap180(deg: number): number {
  const w = wrap360(deg)
  return w > 180 ? w - 360 : w
}

/** Interpolates two angles in radians along the shorter way round. */
export function lerpAngle(a: number, b: number, t: number): number {
  let d = (b - a) % (2 * Math.PI)
  if (d > Math.PI) d -= 2 * Math.PI
  if (d < -Math.PI) d += 2 * Math.PI
  return a + d * t
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v))
}

export function lerpAttitude(a: AttitudeAngles, b: AttitudeAngles, t: number): AttitudeAngles {
  return {
    roll: lerpAngle(a.roll, b.roll, t),
    pitch: a.pitch + (b.pitch - a.pitch) * t,
    yaw: lerpAngle(a.yaw, b.yaw, t),
  }
}

/**
 * SVG transform of the horizon group, around the HUD centre (0, 0):
 * translate along the rotated vertical by the pitch, then rotate by the roll.
 */
export function horizonTransform(rollRad: number, pitchRad: number, pxPerDeg: number): string {
  const rollDeg = -rollRad * RAD_TO_DEG
  const offset = pitchRad * RAD_TO_DEG * pxPerDeg
  return `rotate(${round(rollDeg)}) translate(0 ${round(offset)})`
}

/** The roll pointer on the roll arc turns with the vehicle. */
export function rollPointerTransform(rollRad: number): string {
  return `rotate(${round(-rollRad * RAD_TO_DEG)})`
}

export interface LadderRung {
  deg: number
  y: number
  major: boolean
}

/** Pitch ladder rungs within ±`spanDeg` of the current pitch. */
export function pitchLadder(pitchRad: number, pxPerDeg: number, spanDeg = 25, step = 5): LadderRung[] {
  const pitchDeg = pitchRad * RAD_TO_DEG
  const out: LadderRung[] = []
  const first = Math.ceil((pitchDeg - spanDeg) / step) * step
  for (let deg = first; deg <= pitchDeg + spanDeg; deg += step) {
    if (deg === 0 || Math.abs(deg) > 90) continue
    out.push({ deg, y: -deg * pxPerDeg, major: deg % 10 === 0 })
  }
  return out
}

export interface TapeTick {
  value: number
  /** Offset from the tape centre; screen y grows downward, so higher values are above. */
  offset: number
  label: string | null
}

/** Ticks of a vertical tape (speed, altitude) around `value`. */
export function tapeTicks(
  value: number,
  pxPerUnit: number,
  halfSpan: number,
  step: number,
  labelEvery: number,
) {
  const out: TapeTick[] = []
  const first = Math.ceil((value - halfSpan) / step) * step
  for (let v = first; v <= value + halfSpan + 1e-9; v += step) {
    const rounded = Math.round(v / step) * step
    const labelled = Math.abs(rounded / labelEvery - Math.round(rounded / labelEvery)) < 1e-6
    out.push({
      value: rounded,
      offset: (value - rounded) * pxPerUnit,
      label: labelled ? String(rounded) : null,
    })
  }
  return out
}

const CARDINALS: Record<number, string> = {
  0: 'N',
  45: 'NE',
  90: 'E',
  135: 'SE',
  180: 'S',
  225: 'SW',
  270: 'W',
  315: 'NW',
}

export interface HeadingTick {
  deg: number
  /** Horizontal offset from the tape centre. */
  x: number
  label: string | null
  major: boolean
}

/** Ticks of the heading tape around `headingDeg`. */
export function headingTicks(
  headingDeg: number,
  pxPerDeg: number,
  halfSpanDeg = 45,
  step = 5,
): HeadingTick[] {
  const out: HeadingTick[] = []
  const first = Math.ceil((headingDeg - halfSpanDeg) / step) * step
  for (let d = first; d <= headingDeg + halfSpanDeg; d += step) {
    const deg = wrap360(d)
    const major = deg % 15 === 0
    const label = CARDINALS[deg] ?? (deg % 30 === 0 ? String(deg) : null)
    out.push({ deg, x: (d - headingDeg) * pxPerDeg, label, major })
  }
  return out
}

/**
 * Where to draw between the two latest samples. The display lags one sample
 * behind so it can always interpolate instead of jumping; `t` is clamped,
 * so a stalled stream holds the last attitude instead of extrapolating.
 */
export function interpolationFactor(now: number, prevAt: number, lastAt: number): number {
  const interval = clamp(lastAt - prevAt, 16, 250)
  return clamp((now - lastAt) / interval, 0, 1)
}

function round(v: number): number {
  return Math.round(v * 100) / 100
}
