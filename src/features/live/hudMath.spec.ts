import { describe, expect, it } from 'vitest'
import {
  headingTicks,
  horizonTransform,
  interpolationFactor,
  lerpAngle,
  pitchLadder,
  tapeTicks,
  wrap180,
  wrap360,
} from './hudMath'

const deg = (d: number) => (d * Math.PI) / 180

describe('hudMath', () => {
  it('rotates the horizon against the roll and moves it down with nose-up pitch', () => {
    expect(horizonTransform(0, 0, 4)).toBe('rotate(0) translate(0 0)')
    expect(horizonTransform(deg(30), 0, 4)).toBe('rotate(-30) translate(0 0)')
    expect(horizonTransform(0, deg(10), 4)).toBe('rotate(0) translate(0 40)')
    expect(horizonTransform(deg(-15), deg(-5), 2)).toBe('rotate(15) translate(0 -10)')
  })

  it('wraps angles', () => {
    expect(wrap360(-10)).toBe(350)
    expect(wrap360(720)).toBe(0)
    expect(wrap180(190)).toBe(-170)
    expect(wrap180(180)).toBe(180)
  })

  it('interpolates yaw the short way across north', () => {
    const mid = lerpAngle(deg(350), deg(10), 0.5)
    expect(wrap360((mid * 180) / Math.PI)).toBeCloseTo(0, 6)
    expect(lerpAngle(deg(10), deg(30), 0.5)).toBeCloseTo(deg(20), 9)
  })

  it('builds a pitch ladder without the horizon line', () => {
    const rungs = pitchLadder(0, 3, 12, 5)
    expect(rungs.map((r) => r.deg)).toEqual([-10, -5, 5, 10])
    expect(rungs.find((r) => r.deg === 10)).toEqual({ deg: 10, y: -30, major: true })
  })

  it('puts higher tape values above the centre', () => {
    const ticks = tapeTicks(20, 5, 10, 5, 10)
    expect(ticks.map((t) => t.value)).toEqual([10, 15, 20, 25, 30])
    expect(ticks.find((t) => t.value === 30)?.offset).toBe(-50)
    expect(ticks.filter((t) => t.label).map((t) => t.label)).toEqual(['10', '20', '30'])
  })

  it('labels the heading tape with cardinals across north', () => {
    const ticks = headingTicks(0, 2, 45, 15)
    expect(ticks.map((t) => t.deg)).toEqual([315, 330, 345, 0, 15, 30, 45])
    expect(ticks.find((t) => t.deg === 0)?.label).toBe('N')
    expect(ticks.find((t) => t.deg === 330)?.label).toBe('330')
    expect(ticks.find((t) => t.deg === 45)?.x).toBe(90)
  })

  it('interpolates between samples and holds when the stream stalls', () => {
    expect(interpolationFactor(1000, 900, 950)).toBe(1)
    expect(interpolationFactor(975, 900, 950)).toBe(0.5)
    expect(interpolationFactor(5000, 900, 950)).toBe(1)
    expect(interpolationFactor(940, 900, 950)).toBe(0)
  })
})
