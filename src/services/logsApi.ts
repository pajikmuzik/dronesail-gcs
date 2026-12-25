import {
  commands,
  type ListedLog_Serialize,
  type LogDownloadResult_Serialize,
  type LogError_Serialize,
  type SavedLog_Serialize,
  type VehicleLogs_Serialize,
} from '@/bindings'
import type { LogCsvContent, LogExport, LogFieldRef, LogFormat, LogOpenError, Severity } from '@/bindings'
import type { VehicleClass } from '@/bindings'
import { isTauri } from './tauri'

export type { LogCsvContent, LogExport, LogFieldRef, LogFormat, LogOpenError }
export type ListedLog = ListedLog_Serialize
export type LogError = LogError_Serialize
export type LogDownloadResult = LogDownloadResult_Serialize
export type SavedLog = SavedLog_Serialize
export type VehicleLogs = VehicleLogs_Serialize

// specta types every float as nullable, because JSON has no NaN. The reader
// only sends finite times and positions, so they are plain numbers here;
// what can really be missing stays `null`.

/** Part of a log, in seconds from its start. */
export interface LogSpan {
  start_s: number
  end_s: number
}

export interface LogMessage {
  name: string
  count: number
  fields: { name: string; unit: string | null }[]
}

export type LogEventKind =
  | { kind: 'text'; text: string; severity: Severity | null }
  | { kind: 'event'; id: number }
  | { kind: 'error'; subsystem: number; code: number }

export interface LogEvent {
  time_s: number
  what: LogEventKind
}

export interface LogModeSpan {
  span: LogSpan
  number: number
  name: string | null
}

export interface LogTrackPoint {
  time_s: number
  lat_deg: number
  lon_deg: number
  alt_rel_m: number | null
  yaw_deg: number | null
}

export interface LogSummary {
  name: string
  format: LogFormat
  size_bytes: number
  duration_s: number
  start_unix_ms: number | null
  vehicle_class: VehicleClass | null
  firmware: string | null
  damaged_bytes: number
  messages: LogMessage[]
  modes: LogModeSpan[]
  /** `null` if the log does not say. */
  armed: LogSpan[] | null
  events: LogEvent[]
  track: LogTrackPoint[]
}

export interface LogSeries {
  field: LogFieldRef
  times_s: number[]
  /** `null` breaks the line: no value, or a gap. */
  values: (number | null)[]
  thinned: boolean
  /** A value older than this is not the value of now. */
  gap_s: number
}

export type LogOpened =
  | { outcome: 'opened'; log_id: number; summary: LogSummary }
  | { outcome: 'cancelled' }
  | { outcome: 'failed'; file_name: string; error: LogOpenError }

export interface LogExportRequest {
  log_id: number
  content: LogCsvContent
  window: LogSpan | null
  title: string
  file_stem: string
}

/** Asks the vehicle for its logs. ArduPilot answers only while disarmed. */
export async function vehicleLogs(systemId: number): Promise<VehicleLogs> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return commands.vehicleLogs(systemId)
}

/** Downloads a log into the log folder; resolves when it is complete or has failed. */
export async function vehicleLogDownload(
  systemId: number,
  log: ListedLog['log'],
): Promise<LogDownloadResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return commands.vehicleLogDownload(systemId, log)
}

/** Stops the list or download running with a vehicle. */
export async function vehicleLogsCancel(systemId: number): Promise<void> {
  if (isTauri()) await commands.vehicleLogsCancel(systemId)
}

/** Log files on this computer, newest first. */
export async function savedLogs(): Promise<SavedLog[]> {
  return isTauri() ? commands.savedLogs() : []
}

export async function logOpenSaved(log: SavedLog): Promise<LogOpened> {
  if (!isTauri()) return { outcome: 'cancelled' }
  return (await commands.logOpenSaved(log.file_name, log.format)) as LogOpened
}

/** Shows an open dialog and opens the picked log. */
export async function logOpenFile(title: string, filterName: string): Promise<LogOpened> {
  if (!isTauri()) return { outcome: 'cancelled' }
  return (await commands.logOpenFile(title, filterName)) as LogOpened
}

/** Lets go of the open log and its memory. */
export async function logClose(): Promise<void> {
  if (isTauri()) await commands.logClose()
}

/**
 * Samples of the fields in `window`, plus one on each side so lines reach
 * the edges. `null` when that log is no longer open.
 */
export async function logSeries(
  logId: number,
  fields: LogFieldRef[],
  window: LogSpan | null,
  maxPoints: number,
): Promise<LogSeries[] | null> {
  if (!isTauri()) return null
  return (await commands.logSeries(logId, fields, window, maxPoints)) as LogSeries[] | null
}

/** Shows a save dialog and writes CSV. */
export async function logExport(request: LogExportRequest): Promise<LogExport> {
  if (!isTauri()) return { outcome: 'cancelled' }
  return commands.logExport(request)
}
