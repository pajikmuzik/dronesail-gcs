import { describe, expect, it } from 'vitest'
import { FrameClass, FrameType } from './frameGeometry'
import { motorLayout, motorOfFunction, testLetter } from './motorLayout'

/** Compass angle (0° = front, clockwise), rounded. */
const angle = (m: { x: number; y: number }) =>
  Math.round(((Math.atan2(m.x, m.y) * 180) / Math.PI + 360) % 360)

describe('motorLayout', () => {
  it('matches the ArduPilot quad X: motor 1 front right, counter-clockwise, tested first', () => {
    const quad = motorLayout(FrameClass.Quad, FrameType.X)!
    expect(quad.map((m) => [m.motor, angle(m), m.spin, testLetter(m.testOrder)])).toEqual([
      [1, 45, 'ccw', 'A'],
      [2, 225, 'ccw', 'C'],
      [3, 315, 'cw', 'D'],
      [4, 135, 'cw', 'B'],
    ])
  })

  it('tests motors clockwise from the front for every table', () => {
    for (const [cls, type] of [
      [FrameClass.Quad, FrameType.Plus],
      [FrameClass.Quad, FrameType.X],
      [FrameClass.Quad, FrameType.H],
      [FrameClass.Hexa, FrameType.Plus],
      [FrameClass.Hexa, FrameType.X],
      [FrameClass.Octa, FrameType.Plus],
      [FrameClass.Octa, FrameType.X],
    ] as const) {
      const byOrder = [...motorLayout(cls, type)!].sort((a, b) => a.testOrder - b.testOrder)
      const angles = byOrder.map(angle)
      expect(angles, `${cls}/${type}`).toEqual([...angles].sort((a, b) => a - b))
      expect(byOrder.map((m) => m.testOrder)).toEqual(byOrder.map((_, i) => i + 1))
    }
  })

  it('pairs the two motors on each arm of a coaxial frame', () => {
    const y6 = motorLayout(FrameClass.Y6, null)!
    expect(y6.map((m) => [angle(m), m.pair])).toEqual([
      [60, 0],
      [300, 0],
      [300, 1],
      [180, 0],
      [60, 1],
      [180, 1],
    ])
    const octaQuad = motorLayout(FrameClass.OctaQuad, FrameType.X)!
    expect(new Set(octaQuad.map(angle)).size).toBe(4)
    // Each arm carries one clockwise and one counter-clockwise motor.
    for (const a of new Set(octaQuad.map(angle))) {
      expect(
        octaQuad
          .filter((m) => angle(m) === a)
          .map((m) => m.spin)
          .sort(),
      ).toEqual(['ccw', 'cw'])
    }
  })

  it('knows the two other Y6 layouts', () => {
    const rows = (type: number) =>
      motorLayout(FrameClass.Y6, type)!.map((m) => [angle(m), m.spin, m.testOrder])
    expect(rows(FrameType.Y6B)).toEqual([
      [60, 'cw', 1],
      [60, 'ccw', 2],
      [180, 'cw', 3],
      [180, 'ccw', 4],
      [300, 'cw', 5],
      [300, 'ccw', 6],
    ])
    expect(rows(FrameType.Y6F)).toEqual([
      [180, 'ccw', 3],
      [60, 'ccw', 1],
      [300, 'ccw', 5],
      [180, 'cw', 4],
      [60, 'cw', 2],
      [300, 'cw', 6],
    ])
  })

  it('has no picture for frames without a table', () => {
    expect(motorLayout(FrameClass.Tri, null)).toBeNull()
    expect(motorLayout(FrameClass.Quad, FrameType.VTail)).toBeNull()
    expect(motorLayout(null, FrameType.X)).toBeNull()
  })

  it('reads Motor n from the output function', () => {
    expect(motorOfFunction(33)).toBe(1)
    expect(motorOfFunction(40)).toBe(8)
    expect(motorOfFunction(82)).toBe(9)
    expect(motorOfFunction(85)).toBe(12)
    expect(motorOfFunction(0)).toBeNull()
    expect(motorOfFunction(41)).toBeNull()
    expect(motorOfFunction(null)).toBeNull()
  })
})
