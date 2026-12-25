import { describe, expect, it } from 'vitest'
import { mountWithApp } from '@/test/utils'
import FrameChoices from './FrameChoices.vue'

/** The places where a name may wrap, shown as "|". */
const wraps = (label: string) => {
  const w = mountWithApp(FrameChoices, {
    props: {
      group: 'type',
      label: 'Frame type',
      options: [{ value: 18, label }],
      current: 18,
      shown: 18,
      picture: (value: number) => ({ frameClass: 1, frameType: value }),
    },
  })
  const card = w.get('[data-testid="frame-type-18"]')
  expect(card.attributes('aria-label')).toBe(label)
  expect(card.html()).not.toContain('truncate')
  return card.text().replaceAll('\u200b', '|')
}

describe('FrameChoices', () => {
  it('shows the whole name and lets it wrap between its words', () => {
    expect(wraps('BetaFlightXReversed')).toBe('Beta|FlightX|Reversed')
    expect(wraps('Dynamic Scripting Matrix')).toBe('Dynamic Scripting Matrix')
    expect(wraps('V-Tail')).toMatch(/^V-\|?Tail$/)
    expect(wraps('Y6B')).toBe('Y6B')
  })
})
