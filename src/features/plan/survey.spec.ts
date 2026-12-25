import { describe, expect, it } from 'vitest'
import { bearingDeg, distanceM, localProjection, offsetM, type LatLon } from './geo'
import { MAX_SURVEY_LINES, surveyPath } from './survey'

const ORIGIN = { lat: 47.2, lon: 8.6 }
/** A 200 m × 100 m rectangle (north × east) with its south-west corner at ORIGIN. */
const RECT = [
  offsetM(ORIGIN, 0, 0),
  offsetM(ORIGIN, 200, 0),
  offsetM(ORIGIN, 200, 100),
  offsetM(ORIGIN, 0, 100),
]

function local(points: LatLon[]) {
  const p = localProjection(ORIGIN)
  return points.map((q) => p.toXY(q))
}

describe('survey generator', () => {
  it('lays north-south lines across a rectangle, alternating direction', () => {
    const path = surveyPath(RECT, { spacingM: 20, angleDeg: 0, overshootM: 0 })
    const xy = local(path)
    // 100 m wide at 20 m spacing: 6 lines (centred: 0, 20, …, 100).
    expect(path).toHaveLength(12)
    expect(xy[0]!.x).toBeCloseTo(0, 0)
    expect(xy[11]!.x).toBeCloseTo(100, 0)
    // First line flies north, the second south.
    expect(xy[0]!.y).toBeLessThan(xy[1]!.y)
    expect(xy[2]!.y).toBeGreaterThan(xy[3]!.y)
    expect(distanceM(path[0]!, path[1]!)).toBeCloseTo(200, 0)
  })

  it('extends lines by the overshoot and turns them by the angle', () => {
    const path = surveyPath(RECT, { spacingM: 25, angleDeg: 90, overshootM: 10 })
    // East-west lines: 200 m tall at 25 m → 9 lines, each 100 + 2 × 10 m long.
    expect(path).toHaveLength(18)
    expect(distanceM(path[0]!, path[1]!)).toBeCloseTo(120, 0)
    expect(bearingDeg(path[0]!, path[1]!)).toBeCloseTo(90, 0)
  })

  it('splits lines that cross a concave polygon twice', () => {
    // A "U": the notch is 40–60 m east, from 50 m north up.
    const u = [
      [0, 0],
      [200, 0],
      [200, 40],
      [50, 40],
      [50, 60],
      [200, 60],
      [200, 100],
      [0, 100],
    ].map(([n, e]) => offsetM(ORIGIN, n!, e!))
    const path = surveyPath(u, { spacingM: 20, angleDeg: 90, overshootM: 0 })
    const xy = local(path)
    // Lines lie at 0, 20, …, 200 m north; the one at 160 m crosses both arms.
    const at160 = xy.filter((p) => Math.abs(p.y - 160) < 1)
    expect(at160).toHaveLength(4)
  })

  it('refuses unusable input', () => {
    expect(surveyPath(RECT.slice(0, 2), { spacingM: 20, angleDeg: 0, overshootM: 0 })).toEqual([])
    expect(surveyPath(RECT, { spacingM: 0, angleDeg: 0, overshootM: 0 })).toEqual([])
    expect(surveyPath(RECT, { spacingM: 100 / (MAX_SURVEY_LINES + 5), angleDeg: 0, overshootM: 0 })).toEqual(
      [],
    )
  })
})
