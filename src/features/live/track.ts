import type { Feature, LineString } from 'geojson'
import { distanceM } from '@/composables/useUnits'

/** Points kept in the flight track (older ones are dropped). */
export const TRACK_MAX_POINTS = 3000
/** A new point is added only after the vehicle moved this far. */
export const TRACK_MIN_STEP_M = 1

/** The vehicle's recent path, as a capped ring of `[lon, lat]` points. */
export class Track {
  private points: [number, number][] = []

  constructor(
    private readonly max = TRACK_MAX_POINTS,
    private readonly minStepM = TRACK_MIN_STEP_M,
  ) {}

  /** Adds a position; returns `true` when the track changed. */
  add(lon: number, lat: number): boolean {
    const last = this.points.at(-1)
    if (last && distanceM(last[1], last[0], lat, lon) < this.minStepM) return false
    this.points.push([lon, lat])
    if (this.points.length > this.max) this.points.splice(0, this.points.length - this.max)
    return true
  }

  clear() {
    this.points = []
  }

  get length() {
    return this.points.length
  }

  geojson(): Feature<LineString> {
    return {
      type: 'Feature',
      properties: {},
      geometry: { type: 'LineString', coordinates: [...this.points] },
    }
  }
}
