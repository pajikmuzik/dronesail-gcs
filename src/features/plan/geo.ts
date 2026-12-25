/** Small geodesy helpers for planning distances (metres, degrees). */

export const EARTH_RADIUS_M = 6_371_000
const RAD = Math.PI / 180

export interface LatLon {
  lat: number
  lon: number
}

/** Great-circle distance (haversine). */
export function distanceM(a: LatLon, b: LatLon): number {
  const dLat = (b.lat - a.lat) * RAD
  const dLon = (b.lon - a.lon) * RAD
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(a.lat * RAD) * Math.cos(b.lat * RAD) * Math.sin(dLon / 2) ** 2
  return 2 * EARTH_RADIUS_M * Math.asin(Math.min(1, Math.sqrt(h)))
}

/** Initial bearing from `a` to `b`, 0–360° clockwise from north. */
export function bearingDeg(a: LatLon, b: LatLon): number {
  const y = Math.sin((b.lon - a.lon) * RAD) * Math.cos(b.lat * RAD)
  const x =
    Math.cos(a.lat * RAD) * Math.sin(b.lat * RAD) -
    Math.sin(a.lat * RAD) * Math.cos(b.lat * RAD) * Math.cos((b.lon - a.lon) * RAD)
  return (Math.atan2(y, x) / RAD + 360) % 360
}

/**
 * A flat east/north projection around `origin` (equirectangular). Accurate
 * to well under 0.1 % across a few kilometres, which is what a survey or a
 * fence spans.
 */
export function localProjection(origin: LatLon) {
  const kx = EARTH_RADIUS_M * Math.cos(origin.lat * RAD) * RAD
  const ky = EARTH_RADIUS_M * RAD
  return {
    toXY: (p: LatLon) => ({ x: (p.lon - origin.lon) * kx, y: (p.lat - origin.lat) * ky }),
    toLatLon: (x: number, y: number): LatLon => ({ lat: origin.lat + y / ky, lon: origin.lon + x / kx }),
  }
}

/** The point `northM` metres north and `eastM` metres east of `p` (flat, short range). */
export function offsetM(p: LatLon, northM: number, eastM: number): LatLon {
  return localProjection(p).toLatLon(eastM, northM)
}
