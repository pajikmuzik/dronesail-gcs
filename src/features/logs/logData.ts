import uPlot from 'uplot'
import type { Feature, MultiLineString } from 'geojson'
import type {
  LogEventKind,
  LogFieldRef,
  LogMessage,
  LogSeries,
  LogSpan,
  LogSummary,
  LogTrackPoint,
} from '@/services/logsApi'

/** ArduPilot's `LogEvent` numbers for arming (AP_Logger.h). */
const EVENT_ARMED = 10
const EVENT_DISARMED = 11
/** Positions further apart than this are not joined on the map. */
export const TRACK_GAP_S = 5

// ---- plots ------------------------------------------------------------------

/**
 * One time axis for fields of messages logged at different moments. Where a
 * field has no sample the value is `undefined`, which uPlot draws through; a
 * `null` from the log stays and breaks the line.
 */
export function alignSeries(series: readonly LogSeries[]): uPlot.AlignedData {
  if (series.length === 0) return [[]]
  return uPlot.join(series.map((s) => [s.times_s, s.values]))
}

/** Whether a part of the log shows anything of a field: samples in it, or a line across it. */
export function hasLineIn({ times_s, values }: LogSeries, { start_s, end_s }: LogSpan): boolean {
  const first = lastAtOrBefore(times_s, start_s, (x) => x)
  const known = (i: number) => (values[i] ?? null) !== null
  for (let i = Math.max(0, first); i < times_s.length && times_s[i]! <= end_s; i++) {
    if (times_s[i]! >= start_s && known(i)) return true
  }
  return first >= 0 && known(first) && known(first + 1)
}

/** The value a field had at a time: its latest sample until then, unless that is too old to count. */
export function valueAt(series: LogSeries | undefined, time: number): number | null {
  if (!series) return null
  const index = lastAtOrBefore(series.times_s, time, (x) => x)
  if (index < 0 || time - series.times_s[index]! > series.gap_s) return null
  return series.values[index] ?? null
}

/** Index of the last item at or before `time`, −1 if there is none. Items are in time order. */
export function lastAtOrBefore<T>(items: readonly T[], time: number, timeOf: (item: T) => number): number {
  let low = 0
  let high = items.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (timeOf(items[middle]!) <= time) low = middle + 1
    else high = middle
  }
  return low - 1
}

/** Round steps in seconds for time axes: 1-2-5 below a minute, then whole minutes and hours. */
const TIME_STEPS = [
  0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400,
  36000, 86400,
]

/** At most `max` round times in a span, and the digits their labels need. */
export function timeTicks({ start_s, end_s }: LogSpan, max: number): { times: number[]; digits: number } {
  const width = end_s - start_s
  if (!(width > 0) || max < 1) return { times: [], digits: 0 }
  const step = TIME_STEPS.find((s) => width / s <= max) ?? Math.ceil(width / max / 86400) * 86400
  const times: number[] = []
  // Multiplied, not added up, so that rounding errors do not grow.
  // `+ 0` turns −0 into 0.
  for (let i = Math.ceil(start_s / step - 1e-9) + 0; i * step <= end_s + step * 1e-9; i++)
    times.push(i * step)
  return { times, digits: step >= 1 ? 0 : step >= 0.1 ? 1 : 2 }
}

// ---- track --------------------------------------------------------------------

export interface TrackPosition {
  lat_deg: number
  lon_deg: number
  alt_rel_m: number | null
  yaw_deg: number | null
  /** The last known place, but the log has none for this time. */
  stale: boolean
}

const mix = (a: number, b: number, k: number) => a + (b - a) * k

/** Turns the short way round: from 350° to 10° goes through north. */
function mixAngle(a: number, b: number, k: number): number {
  const turn = ((((b - a) % 360) + 540) % 360) - 180
  return (a + turn * k + 360) % 360
}

/**
 * Where the vehicle was. Between two points it is interpolated; in a gap, and
 * after the last point, it stays at the last known place, marked as stale and
 * without an altitude. `null` before the first position.
 */
export function positionAt(track: readonly LogTrackPoint[], time: number): TrackPosition | null {
  const index = lastAtOrBefore(track, time, (p) => p.time_s)
  const a = track[index]
  if (!a) return null
  const b = track[index + 1]
  if (time - a.time_s > TRACK_GAP_S) return { ...a, alt_rel_m: null, stale: true }
  if (!b || b.time_s - a.time_s > TRACK_GAP_S || b.time_s <= a.time_s) return { ...a, stale: false }
  const k = (time - a.time_s) / (b.time_s - a.time_s)
  return {
    lat_deg: mix(a.lat_deg, b.lat_deg, k),
    lon_deg: mix(a.lon_deg, b.lon_deg, k),
    alt_rel_m: a.alt_rel_m === null || b.alt_rel_m === null ? a.alt_rel_m : mix(a.alt_rel_m, b.alt_rel_m, k),
    yaw_deg: a.yaw_deg === null || b.yaw_deg === null ? a.yaw_deg : mixAngle(a.yaw_deg, b.yaw_deg, k),
    stale: false,
  }
}

/** The track as lines, broken where positions are missing. */
export function trackShape(track: readonly LogTrackPoint[]): Feature<MultiLineString> {
  const lines: [number, number][][] = []
  let previous: LogTrackPoint | null = null
  for (const point of track) {
    if (!previous || point.time_s - previous.time_s > TRACK_GAP_S) lines.push([])
    lines[lines.length - 1]!.push([point.lon_deg, point.lat_deg])
    previous = point
  }
  return {
    type: 'Feature',
    properties: {},
    geometry: { type: 'MultiLineString', coordinates: lines.filter((line) => line.length > 1) },
  }
}

/** West, south, east, north of the track; `null` without positions. */
export function trackBounds(track: readonly LogTrackPoint[]): [number, number, number, number] | null {
  if (track.length === 0) return null
  // A loop: spreading ten thousand points into Math.min is slow and can overflow the stack.
  let [west, south, east, north] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const p of track) {
    west = Math.min(west, p.lon_deg)
    east = Math.max(east, p.lon_deg)
    south = Math.min(south, p.lat_deg)
    north = Math.max(north, p.lat_deg)
  }
  return [west, south, east, north]
}

// ---- events -------------------------------------------------------------------

export type LogStoryEntry =
  | { time_s: number; kind: 'mode'; number: number; name: string | null }
  | { time_s: number; kind: 'armed'; armed: boolean }
  | { time_s: number; kind: 'log'; what: LogEventKind }

/**
 * Mode changes, arming and the log's own events in one list. Telemetry logs
 * have no arming event, so there it comes from the armed spans.
 */
export function logStory(summary: LogSummary): LogStoryEntry[] {
  const entries: LogStoryEntry[] = summary.events.map((e) => ({
    time_s: e.time_s,
    kind: 'log',
    what: e.what,
  }))
  for (const m of summary.modes) {
    entries.push({ time_s: m.span.start_s, kind: 'mode', number: m.number, name: m.name })
  }
  const logged = summary.events.some(
    ({ what }) => what.kind === 'event' && (what.id === EVENT_ARMED || what.id === EVENT_DISARMED),
  )
  if (!logged) {
    for (const span of summary.armed ?? []) {
      // At the very start or end the log was cut there; nothing changed.
      if (span.start_s > 0) entries.push({ time_s: span.start_s, kind: 'armed', armed: true })
      if (span.end_s < summary.duration_s) entries.push({ time_s: span.end_s, kind: 'armed', armed: false })
    }
  }
  return entries.sort((a, b) => a.time_s - b.time_s)
}

// ---- field picker ---------------------------------------------------------------

export type PickerRow =
  | { kind: 'message'; name: string; count: number; open: boolean }
  | { kind: 'field'; ref: LogFieldRef; unit: string | null }

/**
 * Rows of the field picker. "att.ro" looks for a field in a message; a word
 * matches message names (then all fields show) or field names.
 */
export function pickerRows(
  messages: readonly LogMessage[],
  search: string,
  open: ReadonlySet<string>,
): PickerRow[] {
  const text = search.trim().toLowerCase()
  const dot = text.indexOf('.')
  const rows: PickerRow[] = []
  for (const m of messages) {
    if (m.fields.length === 0) continue
    const name = m.name.toLowerCase()
    let fields = m.fields
    if (dot >= 0) {
      if (!name.includes(text.slice(0, dot))) continue
      fields = fields.filter((f) => f.name.toLowerCase().includes(text.slice(dot + 1)))
    } else if (text && !name.includes(text)) {
      fields = fields.filter((f) => f.name.toLowerCase().includes(text))
    }
    if (fields.length === 0) continue
    // A search opens what it found, except when only the message's name matched.
    const found = text !== '' && (dot >= 0 || !name.includes(text))
    const isOpen = found || open.has(m.name)
    rows.push({ kind: 'message', name: m.name, count: m.count, open: isOpen })
    if (!isOpen) continue
    for (const f of fields) {
      rows.push({ kind: 'field', ref: { message: m.name, field: f.name }, unit: f.unit })
    }
  }
  return rows
}
