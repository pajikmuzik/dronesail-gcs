import { describe, expect, it } from 'vitest'
import { visibleRange } from './useVirtualRows'

describe('visibleRange', () => {
  it('renders the visible rows plus overscan', () => {
    // 44 px rows, 440 px viewport: rows 0–10 visible, 8 more below.
    expect(visibleRange(0, 440, 44, 1400)).toEqual({ start: 0, end: 19 })
    // Scrolled to row 100.
    expect(visibleRange(4400, 440, 44, 1400)).toEqual({ start: 92, end: 119 })
  })

  it('stays inside the list', () => {
    expect(visibleRange(1e9, 440, 44, 1400).end).toBe(1400)
    expect(visibleRange(-50, 440, 44, 5)).toEqual({ start: 0, end: 5 })
    expect(visibleRange(0, 440, 44, 0)).toEqual({ start: 0, end: 0 })
  })
})
