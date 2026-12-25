import { describe, expect, it } from 'vitest'
import type { LogSeries, LogSummary, LogTrackPoint } from '@/services/logsApi'
import {
  alignSeries,
  hasLineIn,
  logStory,
  pickerRows,
  positionAt,
  timeTicks,
  trackBounds,
  trackShape,
  valueAt,
} from './logData'

const series = (times_s: number[], values: (number | null)[]): LogSeries => ({
  field: { message: 'ATT', field: 'Roll' },
  times_s,
  values,
  thinned: false,
  gap_s: 2,
})
const point = (time_s: number, patch: Partial<LogTrackPoint> = {}): LogTrackPoint => ({
  time_s,
  lat_deg: 49,
  lon_deg: 16,
  alt_rel_m: 0,
  yaw_deg: 0,
  ...patch,
})

describe('plots', () => {
  it('puts fields logged at different moments on one time axis and keeps gaps', () => {
    const [times, a, b] = alignSeries([series([0, 1, 2], [1, null, 3]), series([1, 1.5], [7, 8])])
    expect([...times]).toEqual([0, 1, 1.5, 2])
    // null breaks the line, undefined is drawn through.
    expect([...a!]).toEqual([1, null, undefined, 3])
    expect([...b!]).toEqual([undefined, 7, 8, undefined])
    expect(alignSeries([])).toEqual([[]])
  })

  it('reads the latest value at a time, and none before the first sample or in a gap', () => {
    const s = series([1, 2, 3], [10, null, 30])
    expect(valueAt(s, 0.5)).toBeNull()
    expect(valueAt(s, 1.9)).toBe(10)
    expect(valueAt(s, 2.5)).toBeNull()
    expect(valueAt(s, 5)).toBe(30)
    // Too old: the vehicle stopped logging it.
    expect(valueAt(s, 5.1)).toBeNull()
    expect(valueAt(undefined, 1)).toBeNull()
  })

  it('knows when a part of the log has nothing to draw', () => {
    const s = series([1, 2, 10, 11], [5, 6, 7, null])
    expect(hasLineIn(s, { start_s: 1.5, end_s: 3 })).toBe(true)
    // No sample inside, but the line runs across.
    expect(hasLineIn(s, { start_s: 4, end_s: 6 })).toBe(true)
    expect(hasLineIn(s, { start_s: 12, end_s: 20 })).toBe(false)
    expect(hasLineIn(s, { start_s: 0, end_s: 0.5 })).toBe(false)
    expect(hasLineIn(series([1, 2], [5, null]), { start_s: 1.5, end_s: 9 })).toBe(false)
  })

  it('picks round times for an axis', () => {
    expect(timeTicks({ start_s: 0, end_s: 306 }, 6)).toEqual({
      times: [0, 60, 120, 180, 240, 300],
      digits: 0,
    })
    const close = timeTicks({ start_s: 10.12, end_s: 10.62 }, 5)
    expect(close.digits).toBe(1)
    expect(close.times.map((t) => t.toFixed(1))).toEqual(['10.2', '10.3', '10.4', '10.5', '10.6'])
    expect(timeTicks({ start_s: 0, end_s: 0 }, 5).times).toEqual([])
  })
})

describe('track', () => {
  it('interpolates between points and turns the short way through north', () => {
    const track = [
      point(0, { yaw_deg: 350, alt_rel_m: 0 }),
      point(2, { lat_deg: 50, yaw_deg: 10, alt_rel_m: 10 }),
    ]
    expect(positionAt(track, 1)).toEqual({
      lat_deg: 49.5,
      lon_deg: 16,
      alt_rel_m: 5,
      yaw_deg: 0,
      stale: false,
    })
  })

  it('stays at the last known place in a gap and has none before the first', () => {
    const track = [point(1), point(60, { lat_deg: 50 })]
    expect(positionAt(track, 0)).toBeNull()
    expect(positionAt(track, 3)).toMatchObject({ lat_deg: 49, alt_rel_m: 0, stale: false })
    // Where it was last, but not how high it is now.
    expect(positionAt(track, 30)).toMatchObject({ lat_deg: 49, alt_rel_m: null, stale: true })
    expect(positionAt(track, 99)).toMatchObject({ lat_deg: 50, alt_rel_m: null, stale: true })
  })

  it('breaks the line where positions are missing', () => {
    const shape = trackShape([point(0), point(1), point(30), point(31), point(90)])
    expect(shape.geometry.coordinates.map((line) => line.length)).toEqual([2, 2])
    expect(trackBounds([point(0), point(1, { lat_deg: 50, lon_deg: 15 })])).toEqual([15, 49, 16, 50])
    expect(trackBounds([])).toBeNull()
  })
})

describe('events', () => {
  const summary = (patch: Partial<LogSummary>): LogSummary => ({
    name: 'x.bin',
    format: 'dataflash',
    size_bytes: 1,
    duration_s: 100,
    start_unix_ms: null,
    vehicle_class: 'copter',
    firmware: null,
    damaged_bytes: 0,
    messages: [],
    modes: [{ span: { start_s: 0, end_s: 100 }, number: 5, name: 'LOITER' }],
    armed: [{ start_s: 20, end_s: 80 }],
    events: [],
    track: [],
    ...patch,
  })

  it('lists arming from the armed spans when the log has no event for it', () => {
    expect(logStory(summary({})).map((e) => [e.time_s, e.kind])).toEqual([
      [0, 'mode'],
      [20, 'armed'],
      [80, 'armed'],
    ])
    const logged = summary({ events: [{ time_s: 20, what: { kind: 'event', id: 10 } }] })
    expect(logStory(logged).map((e) => e.kind)).toEqual(['mode', 'log'])
  })
})

describe('field picker', () => {
  const messages = [
    {
      name: 'ATT',
      count: 100,
      fields: [
        { name: 'Roll', unit: 'deg' },
        { name: 'Pitch', unit: 'deg' },
      ],
    },
    { name: 'RATE', count: 100, fields: [{ name: 'R', unit: 'deg/s' }] },
    { name: 'MSG', count: 3, fields: [] },
  ]
  const text = (search: string, open: string[] = []) =>
    pickerRows(messages, search, new Set(open)).map((r) =>
      r.kind === 'message' ? r.name : `.${r.ref.field}`,
    )

  it('hides messages without numbers and shows fields of open messages', () => {
    expect(text('')).toEqual(['ATT', 'RATE'])
    expect(text('', ['ATT'])).toEqual(['ATT', '.Roll', '.Pitch', 'RATE'])
  })

  it('finds "message.field", field names and message names', () => {
    expect(text('att.ro')).toEqual(['ATT', '.Roll'])
    expect(text('pitch')).toEqual(['ATT', '.Pitch'])
    expect(text('rat')).toEqual(['RATE'])
    expect(text('nothing')).toEqual([])
  })
})
