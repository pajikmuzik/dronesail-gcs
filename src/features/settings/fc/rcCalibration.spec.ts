import { describe, expect, it, vi } from 'vitest'
import { addSample, finishCapture, idle, startCapture, writeAll, type Range } from './rcCalibration'

const oldRange = (min: number | null, trim: number | null, max: number | null): Range => ({
  min_us: min,
  trim_us: trim,
  max_us: max,
})

describe('RC calibration', () => {
  it('ignores samples unless capturing', () => {
    expect(addSample(idle(), [1500])).toEqual(idle())
  })

  it('widens each channel and takes the trim from the last sample', () => {
    let s = startCapture()
    for (const sample of [
      [1500, 1500, 1000],
      [1010, 1990, 1000],
      [1990, 1005, 1000],
      [1502, 1498, 1003],
    ]) {
      s = addSample(s, sample)
    }
    const review = finishCapture(s, () => oldRange(1100, 1500, 1900))
    expect(review.phase).toBe('review')
    if (review.phase !== 'review') return
    expect(review.proposal.changed.map((c) => [c.channel, c.next])).toEqual([
      [1, { min_us: 1010, trim_us: 1502, max_us: 1990 }],
      [2, { min_us: 1005, trim_us: 1498, max_us: 1990 }],
    ])
    // Channel 3 (throttle never moved) keeps its values.
    expect(review.proposal.unmoved).toEqual([3])
    expect(review.proposal.writes).toEqual([
      { name: 'RC1_MIN', value: 1010 },
      { name: 'RC1_TRIM', value: 1502 },
      { name: 'RC1_MAX', value: 1990 },
      { name: 'RC2_MIN', value: 1005 },
      { name: 'RC2_TRIM', value: 1498 },
      { name: 'RC2_MAX', value: 1990 },
    ])
  })

  it('skips pulses ArduPilot would not accept and channels without signal', () => {
    let s = startCapture()
    s = addSample(s, [0, 1000, 65535])
    s = addSample(s, [0, 2000, 900])
    s = addSample(s, [0, 2300, 2100])
    if (s.phase !== 'capturing') throw new Error('not capturing')
    expect(s.seen[0]).toBeNull()
    expect(s.seen[1]).toEqual({ low_us: 1000, high_us: 2000, last_us: 2000, live: false })
    expect(s.seen[2]).toEqual({ low_us: 900, high_us: 2100, last_us: 2100, live: true })
  })

  it('keeps a channel the receiver stops reporting', () => {
    let s = startCapture()
    s = addSample(s, [1000, 1000])
    s = addSample(s, [2000])
    if (s.phase !== 'capturing') throw new Error('not capturing')
    expect(s.seen[1]).toEqual({ low_us: 1000, high_us: 1000, last_us: 1000, live: false })
  })

  it('keeps the values of a channel that lost signal before Finish', () => {
    let s = startCapture()
    s = addSample(s, [1000, 1000])
    s = addSample(s, [2000, 2000])
    s = addSample(s, [1500, 0])
    const review = finishCapture(s, () => oldRange(1100, 1500, 1900))
    if (review.phase !== 'review') throw new Error('no review')
    expect(review.proposal.changed.map((c) => c.channel)).toEqual([1])
    expect(review.proposal.lost).toEqual([2])
    expect(review.proposal.writes.some((w) => w.name.startsWith('RC2_'))).toBe(false)
  })

  it('flags a stick trim far from the middle, but not the throttle', () => {
    let s = startCapture()
    s = addSample(s, [1000, 1000, 1000])
    s = addSample(s, [2000, 2000, 2000])
    s = addSample(s, [1800, 1520, 1000])
    const review = finishCapture(s, () => oldRange(null, null, null), new Set([1, 2]))
    expect(review.phase === 'review' && review.proposal.offCentre).toEqual([1])
  })

  it('writes only the values that change', () => {
    let s = startCapture()
    s = addSample(s, [1100])
    s = addSample(s, [1900])
    s = addSample(s, [1500])
    const review = finishCapture(s, () => oldRange(1100, 1500, 1950))
    expect(review.phase === 'review' && review.proposal.writes).toEqual([{ name: 'RC1_MAX', value: 1900 }])
  })

  it('stops writing at the first failure', async () => {
    const write = vi
      .fn<(name: string, value: number) => Promise<string | null>>()
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce('timeout')
    const progress = vi.fn()
    const result = await writeAll(
      [
        { name: 'A', value: 1 },
        { name: 'B', value: 2 },
        { name: 'C', value: 3 },
      ],
      write,
      progress,
    )
    expect(result).toEqual({ done: 1, failed: { name: 'B', error: 'timeout' } })
    expect(write).toHaveBeenCalledTimes(2)
    expect(progress).toHaveBeenCalledWith(1)
  })
})
