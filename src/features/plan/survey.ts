import { localProjection, type LatLon } from './geo'

export interface SurveyOptions {
  /** Distance between neighbouring lines. */
  spacingM: number
  /** Direction of the lines, degrees clockwise from north. */
  angleDeg: number
  /** How far each line runs past the polygon edge, for the turn. */
  overshootM: number
}

/** Lines further apart than this many would make an unusable mission. */
export const MAX_SURVEY_LINES = 500

const RAD = Math.PI / 180
/** Lines on the polygon's outermost edges are moved this far inside, so they cross it. */
const EDGE_INSET_M = 1e-6

/**
 * A lawnmower pattern over a polygon: parallel lines `spacingM` apart at
 * `angleDeg`, flown in alternating directions, each line extended by
 * `overshootM` at both ends. Returns the line start and end points in
 * flight order (two per line, more for a concave polygon that a line
 * crosses several times). Empty if the polygon or spacing is unusable.
 */
export function surveyPath(polygon: readonly LatLon[], options: SurveyOptions): LatLon[] {
  const { spacingM, angleDeg, overshootM } = options
  if (polygon.length < 3 || !(spacingM > 0) || !Number.isFinite(angleDeg)) return []
  const origin = {
    lat: polygon.reduce((s, p) => s + p.lat, 0) / polygon.length,
    lon: polygon.reduce((s, p) => s + p.lon, 0) / polygon.length,
  }
  const proj = localProjection(origin)
  // Along the lines (d) and across them (n), in east/north metres.
  const d = { x: Math.sin(angleDeg * RAD), y: Math.cos(angleDeg * RAD) }
  const n = { x: d.y, y: -d.x }
  const pts = polygon.map((p) => {
    const { x, y } = proj.toXY(p)
    return { u: x * d.x + y * d.y, v: x * n.x + y * n.y }
  })
  const vs = pts.map((p) => p.v)
  const vMin = Math.min(...vs)
  const vMax = Math.max(...vs)
  // A width a hair under a whole number of spacings (rounding) still gets its last line.
  const lines = Math.floor((vMax - vMin) / spacingM + 1e-3) + 1
  if (lines > MAX_SURVEY_LINES) return []
  // Centre the lines across the polygon.
  const first = vMin + (vMax - vMin - (lines - 1) * spacingM) / 2

  const toLatLon = (u: number, v: number) => proj.toLatLon(u * d.x + v * n.x, u * d.y + v * n.y)
  const path: LatLon[] = []
  let line = 0
  for (let k = 0; k < lines; k++) {
    const v = Math.min(Math.max(first + k * spacingM, vMin + EDGE_INSET_M), vMax - EDGE_INSET_M)
    const crossings: number[] = []
    for (let i = 0; i < pts.length; i++) {
      const a = pts[i]!
      const b = pts[(i + 1) % pts.length]!
      if (a.v === b.v) continue
      // Half-open, so a vertex on the line counts once.
      if ((v >= a.v && v < b.v) || (v >= b.v && v < a.v)) {
        crossings.push(a.u + ((v - a.v) / (b.v - a.v)) * (b.u - a.u))
      }
    }
    crossings.sort((x, y) => x - y)
    const segments: [number, number][] = []
    for (let i = 0; i + 1 < crossings.length; i += 2) {
      segments.push([crossings[i]! - overshootM, crossings[i + 1]! + overshootM])
    }
    if (segments.length === 0) continue
    const forward = line % 2 === 0
    const ordered = forward ? segments : segments.reverse().map(([s, e]) => [e, s] as [number, number])
    for (const [s, e] of ordered) path.push(toLatLon(s, v), toLatLon(e, v))
    line++
  }
  return path
}
