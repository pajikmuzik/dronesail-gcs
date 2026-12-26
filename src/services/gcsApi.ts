import { Channel } from '@tauri-apps/api/core'
import {
  commands,
  type ActionRequest,
  type ActionResult,
  type AttitudeSample,
  type FlightMode,
  type StatusMessage_Serialize,
  type TileCacheInfo,
  type VehicleClass,
  type VehicleTelemetry_Serialize,
  type GcsSnapshot_Serialize,
  type LinkInfo_Serialize,
  type LinkRequest_Serialize,
  type LinkType,
  type OutputConfig,
  type OutputInfo_Serialize,
  type SerialPortInfo_Serialize,
  type SitlInstanceInfo_Serialize,
  type SitlStartRequest,
  type SitlStatus_Serialize,
  type StreamGroup,
  type VehicleInfo_Serialize,
  type MissionItem_Serialize,
  type MissionResult_Serialize,
  type MissionType,
  type PlanExportRequest_Deserialize,
  type PlanFile_Serialize,
  type PlanImport_Serialize,
} from '@/bindings'
import { isTauri } from './tauri'

/** The shapes the core sends (every field present, `null` for "unknown"). */
export type GcsSnapshot = GcsSnapshot_Serialize
export type { LinkType }
export type LinkInfo = LinkInfo_Serialize
export type VehicleInfo = VehicleInfo_Serialize
export type OutputInfo = OutputInfo_Serialize
export type SerialPortInfo = SerialPortInfo_Serialize
export type LinkRequest = LinkRequest_Serialize
export type SitlStatus = SitlStatus_Serialize
export type SitlInstanceInfo = SitlInstanceInfo_Serialize
export type StatusMessage = StatusMessage_Serialize
export type VehicleTelemetry = VehicleTelemetry_Serialize

/**
 * A mission item as the editor holds it. The core sends floats as
 * `number | null` (NaN travels as null); positions and altitudes are made
 * plain numbers here, params keep `null` for "unset".
 */
export interface MissionItem {
  command: number
  frame: import('@/bindings').MissionFrame
  param1: number | null
  param2: number | null
  param3: number | null
  param4: number | null
  lat_deg: number
  lon_deg: number
  alt_m: number
  autocontinue: boolean
}
export type MissionResult =
  | { outcome: 'done'; items: MissionItem[]; differences: import('@/bindings').StoredDifference_Serialize[] }
  | { outcome: 'failed'; error: import('@/bindings').MissionError }
export interface PlanFile {
  mission: MissionItem[] | null
  fence: MissionItem[] | null
  rally: MissionItem[] | null
}
export type PlanImport =
  | { outcome: 'cancelled' }
  | { outcome: 'loaded'; file_name: string; plan: PlanFile }
  | { outcome: 'failed'; file_name: string; error: import('@/bindings').PlanFileError }
export type PlanExportRequest = PlanExportRequest_Deserialize

const num = (v: number | null) => v ?? 0

export function normaliseItem(i: MissionItem_Serialize): MissionItem {
  return { ...i, lat_deg: num(i.lat_deg), lon_deg: num(i.lon_deg), alt_m: num(i.alt_m) }
}

const normaliseList = (l: MissionItem_Serialize[] | null) => (l ? l.map(normaliseItem) : null)

function normaliseResult(r: MissionResult_Serialize): MissionResult {
  return r.outcome === 'done' ? { ...r, items: r.items.map(normaliseItem) } : r
}

function normalisePlan(p: PlanFile_Serialize): PlanFile {
  return { mission: normaliseList(p.mission), fence: normaliseList(p.fence), rally: normaliseList(p.rally) }
}
export type {
  AccelCalibration,
  AccelPose,
  ActionRequest,
  ActionResult,
  ActionUnavailable,
  AttitudeSample,
  CommandRejection,
  CompassCalibration,
  CompassCalStatus,
  CustomTileSource,
  FlightMode,
  GpsFix,
  MissionError,
  MissionFrame,
  MissionRejection,
  MissionTransfer,
  MissionType,
  PlanFileError,
  PlanFileFormat,
  Severity,
  StoredDifference,
  TransferStage,
  TileCacheInfo,
  VehicleAction,
  VehicleCalibration,
} from '@/bindings'
export type { SitlStartRequest, SitlVehicle } from '@/bindings'
/** The layer values the core writes (older aliases are only read). */
export type MapLayer = import('@/bindings').MapLayer_Serialize
export type LiveLayout = import('@/bindings').LiveLayout_Serialize
export type {
  GcsWarning,
  LinkConfig,
  LinkState,
  OutputConfig,
  ServoOutputs,
  StreamGroup,
  StreamProfile,
  VehicleClass,
} from '@/bindings'

export function emptySnapshot(): GcsSnapshot {
  return { links: [], outputs: [], vehicles: [], tlog: null, warnings: [], update_blocker: null }
}

/**
 * Calls `onSnapshot` with the core's state, now and whenever it changes
 * (at most 4 Hz). Outside Tauri nothing is connected, so nothing is sent.
 */
export async function subscribeGcs(onSnapshot: (snapshot: GcsSnapshot) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<GcsSnapshot>()
  channel.onmessage = onSnapshot
  await commands.subscribeGcs(channel)
}

export function emptySitlStatus(): SitlStatus {
  return { ardupilot_dir: null, available: [], running: [], last_exit: null }
}

/** Calls `onStatus` with the simulator launcher's state, now and on every change. */
export async function subscribeSitl(onStatus: (status: SitlStatus) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<SitlStatus>()
  channel.onmessage = onStatus
  await commands.subscribeSitl(channel)
}

/** Starts an ArduPilot SITL on this computer and connects to it. */
export async function startSitl(request: SitlStartRequest): Promise<SitlInstanceInfo> {
  if (!isTauri()) throw new Error('Starting a simulator needs the desktop app.')
  return commands.startSitl(request)
}

export async function listSerialPorts(): Promise<SerialPortInfo[]> {
  if (!isTauri()) return []
  return commands.listSerialPorts()
}

export async function openLink(request: LinkRequest): Promise<number> {
  if (!isTauri()) throw new Error('Connecting needs the desktop app.')
  return commands.openLink(request)
}

export async function closeLink(id: number): Promise<void> {
  if (!isTauri()) return
  await commands.closeLink(id)
}

export async function addOutput(config: OutputConfig): Promise<number> {
  if (!isTauri()) throw new Error('Forwarding needs the desktop app.')
  return commands.addOutput(config)
}

export async function removeOutput(id: number): Promise<void> {
  if (!isTauri()) return
  await commands.removeOutput(id)
}

/** Asks a vehicle to do something; resolves with how it ended. */
export async function vehicleAction(request: ActionRequest): Promise<ActionResult> {
  if (!isTauri()) return { outcome: 'unavailable', reason: 'no_vehicle' }
  return commands.vehicleAction(request)
}

/** Reads a mission, fence or rally list from a vehicle. */
export async function missionDownload(systemId: number, missionType: MissionType): Promise<MissionResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return normaliseResult(await commands.missionDownload(systemId, missionType))
}

/** Writes a list to a vehicle, reads it back and compares. */
export async function missionUpload(
  systemId: number,
  missionType: MissionType,
  items: MissionItem[],
): Promise<MissionResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return normaliseResult(await commands.missionUpload(systemId, missionType, items))
}

/**
 * Asks the core for a group of a vehicle's messages that only some pages
 * show (sensors, servo outputs) while such a page is open, or back to the
 * vehicle's own rate.
 */
export async function setPageStreams(systemId: number, group: StreamGroup, enabled: boolean): Promise<void> {
  if (!isTauri()) return
  await commands.setPageStreams(systemId, group, enabled)
}

/** Stops the transfer running with a vehicle; it ends as cancelled. */
export async function missionCancel(systemId: number): Promise<void> {
  if (!isTauri()) return
  await commands.missionCancel(systemId)
}

/** Shows an open dialog and reads the mission file the pilot picks. */
export async function planImport(title: string, filterName: string): Promise<PlanImport> {
  if (!isTauri()) return { outcome: 'cancelled' }
  const result: PlanImport_Serialize = await commands.planImport(title, filterName)
  return result.outcome === 'loaded' ? { ...result, plan: normalisePlan(result.plan) } : result
}

/** Shows a save dialog and writes the file; resolves with its name, or null if cancelled. */
export async function planExport(request: PlanExportRequest): Promise<string | null> {
  if (!isTauri()) return null
  return commands.planExport(request)
}

/** Calls `onSamples` with fresh attitude samples (up to 30 Hz). */
export async function subscribeAttitude(onSamples: (samples: AttitudeSample[]) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<AttitudeSample[]>()
  channel.onmessage = onSamples
  await commands.subscribeAttitude(channel)
}

/** Calls `onMessages` with the console backlog, then new or updated messages. */
export async function subscribeMessages(onMessages: (messages: StatusMessage[]) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<StatusMessage[]>()
  channel.onmessage = onMessages
  await commands.subscribeMessages(channel)
}

export async function flightModes(vehicleClass: VehicleClass): Promise<FlightMode[]> {
  if (!isTauri()) return []
  return commands.flightModes(vehicleClass)
}

export async function tileCacheInfo(): Promise<TileCacheInfo | null> {
  if (!isTauri()) return null
  return commands.tileCacheInfo()
}

export async function clearTileCache(): Promise<void> {
  if (!isTauri()) return
  await commands.clearTileCache()
}

/**
 * URL template of a tile source served by the Rust proxy. Tauri serves
 * custom protocols as `tile://localhost` on macOS/Linux and as
 * `http://tile.localhost` on Windows.
 */
export function tileUrl(source: string): string {
  const windows = typeof navigator !== 'undefined' && navigator.userAgent.includes('Windows')
  const base = windows ? 'http://tile.localhost' : 'tile://localhost'
  return `${base}/${source}/{z}/{x}/{y}`
}
