import { describe, expect, it } from 'vitest'
import { FrameClass, FrameType, USES_FRAME_TYPE, frameShape } from './frameGeometry'

/** Compass angle of a rotor (0° = front, clockwise), rounded. */
const angle = (r: { x: number; y: number }) =>
  Math.round(((Math.atan2(r.x, r.y) * 180) / Math.PI + 360) % 360)

describe('frameShape', () => {
  it('puts a quad X between the axes and a quad + on them', () => {
    const x = frameShape(FrameClass.Quad, FrameType.X)
    const plus = frameShape(FrameClass.Quad, FrameType.Plus)
    expect(x?.kind === 'rotors' && x.rotors.map(angle)).toEqual([45, 135, 225, 315])
    expect(plus?.kind === 'rotors' && plus.rotors.map(angle)).toEqual([0, 90, 180, 270])
  })

  it('draws the body of an H and an I frame', () => {
    expect(frameShape(FrameClass.Quad, FrameType.H)).toMatchObject({ body: 'h' })
    expect(frameShape(FrameClass.Hexa, FrameType.I)).toMatchObject({ body: 'i' })
    expect(frameShape(FrameClass.Hexa, FrameType.X)).toMatchObject({ body: 'none' })
  })

  it('stacks two rotors per arm on coaxial frames', () => {
    const octaQuad = frameShape(FrameClass.OctaQuad, FrameType.X)
    expect(octaQuad?.kind === 'rotors' && octaQuad.rotors).toHaveLength(4)
    expect(octaQuad?.kind === 'rotors' && octaQuad.rotors.every((r) => r.coax)).toBe(true)
    const y6 = frameShape(FrameClass.Y6, null)
    expect(y6?.kind === 'rotors' && y6.rotors.map(angle)).toEqual([300, 60, 180])
  })

  it('counts the arms of each round frame', () => {
    const count = (cls: number) => {
      const s = frameShape(cls, FrameType.X)
      return s?.kind === 'rotors' ? s.rotors.length : null
    }
    expect(count(FrameClass.Hexa)).toBe(6)
    expect(count(FrameClass.Octa)).toBe(8)
    expect(count(FrameClass.DodecaHexa)).toBe(6)
    expect(count(FrameClass.Deca)).toBe(10)
  })

  it('draws helicopters as rotor discs and has no picture for undefined or scripted frames', () => {
    expect(frameShape(FrameClass.Heli, null)).toEqual({ kind: 'heli', discs: 1 })
    expect(frameShape(FrameClass.HeliDual, null)).toEqual({ kind: 'heli', discs: 2 })
    expect(frameShape(FrameClass.Undefined, null)).toBeNull()
    expect(frameShape(15, null)).toBeNull()
  })

  it('knows which classes use FRAME_TYPE', () => {
    expect(USES_FRAME_TYPE.has(FrameClass.Quad)).toBe(true)
    expect(USES_FRAME_TYPE.has(FrameClass.Tri)).toBe(false)
    expect(USES_FRAME_TYPE.has(FrameClass.Heli)).toBe(false)
  })
})
