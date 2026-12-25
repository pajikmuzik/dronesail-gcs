import type { AttitudeSample } from '@/services/gcsApi'
import { interpolationFactor, lerpAttitude, type AttitudeAngles } from './hudMath'

interface Stamped extends AttitudeAngles {
  at: number
}

/**
 * The latest attitude samples of one vehicle, outside Vue's reactivity: the
 * HUD reads them in its animation frame (up to 60 Hz) and samples arrive at
 * up to 30 Hz, which would otherwise re-render components needlessly.
 */
export class AttitudeFeed {
  private prev: Stamped | null = null
  private last: Stamped | null = null
  private readonly listeners = new Set<() => void>()
  systemId: number | null = null

  push(samples: AttitudeSample[], now = performance.now()) {
    const sample = samples.find((s) => s.system_id === this.systemId)
    if (!sample) return
    const next = {
      roll: sample.roll_rad ?? 0,
      pitch: sample.pitch_rad ?? 0,
      yaw: sample.yaw_rad ?? 0,
      at: now,
    }
    this.prev = this.last ?? next
    this.last = next
    this.changed()
  }

  /** Follow another vehicle (or none); forgets the old one's samples. */
  select(systemId: number | null) {
    if (systemId === this.systemId) return
    this.systemId = systemId
    this.prev = null
    this.last = null
    this.changed()
  }

  /** Calls back on every new sample and change of vehicle; returns the way to stop. */
  onChange(listener: () => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private changed() {
    this.listeners.forEach((listener) => listener())
  }

  /** Time of the latest sample, or `null` before the first one. */
  get lastAt(): number | null {
    return this.last?.at ?? null
  }

  /** The newest attitude, without interpolation. */
  get latest(): AttitudeAngles | null {
    return this.last
  }

  /** Whether later frames would show the same as one at `now`. */
  settled(now: number): boolean {
    return !this.last || !this.prev || interpolationFactor(now, this.prev.at, this.last.at) === 1
  }

  /** The attitude to draw now, interpolated between the two latest samples. */
  sample(now = performance.now()): AttitudeAngles | null {
    if (!this.last || !this.prev) return null
    return lerpAttitude(this.prev, this.last, interpolationFactor(now, this.prev.at, this.last.at))
  }
}

export const attitudeFeed = new AttitudeFeed()
