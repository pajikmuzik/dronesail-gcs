import {
  commands,
  type ParamExport_Serialize,
  type ParamExportRequest,
  type ParamImport,
  type ParamList_Serialize,
  type ParamMeta_Serialize,
  type ParamMetaResult_Serialize,
  type ParamMetaSet_Serialize,
  type ParamResult_Serialize,
  type ParamSetResult_Serialize,
  type Param_Serialize,
} from '@/bindings'
import { isTauri } from './tauri'

export type Param = Param_Serialize
export type ParamList = ParamList_Serialize
export type ParamResult = ParamResult_Serialize
export type ParamExport = ParamExport_Serialize
export type ParamSetResult = ParamSetResult_Serialize
export type ParamMeta = ParamMeta_Serialize
export type ParamMetaSet = ParamMetaSet_Serialize
export type ParamMetaResult = ParamMetaResult_Serialize
export type { ParamImport }
export type {
  InvalidValue,
  MetaError,
  MetaSource,
  MetaVehicle,
  ParamError,
  ParamFile,
  ParamFileEntry,
  ParamSource,
  ParamStage,
  ParamTransfer,
  ParamType,
} from '@/bindings'

const notConnected: ParamResult = { outcome: 'failed', error: { kind: 'no_vehicle' } }

/** Downloads every parameter of a vehicle; joins a download already running. */
export async function paramsDownload(systemId: number): Promise<ParamResult> {
  if (!isTauri()) return notConnected
  return commands.paramsDownload(systemId)
}

/** The list downloaded last, kept current with values the vehicle announced since. */
export async function paramsGet(systemId: number): Promise<ParamResult> {
  if (!isTauri()) return notConnected
  return commands.paramsGet(systemId)
}

/** Shows a save dialog and writes the vehicle's parameters as a `.param` file. */
export async function paramsExport(request: ParamExportRequest): Promise<ParamExport> {
  if (!isTauri()) return { outcome: 'cancelled' }
  return commands.paramsExport(request)
}

/**
 * Writes one parameter and resolves once the vehicle echoed the value
 * (ADR 0007). Only call it after the pilot confirmed the change. `held`: with
 * the hold; without it the core writes only to a disarmed vehicle (ADR 0028).
 */
export async function paramsSet(
  systemId: number,
  name: string,
  value: number,
  held: boolean,
): Promise<ParamSetResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return commands.paramsSet(systemId, name, value, held)
}

/** Shows an open dialog and reads a `.param` file to compare. Writes nothing. */
export async function paramsImport(title: string): Promise<ParamImport> {
  if (!isTauri()) return { outcome: 'cancelled' }
  return commands.paramsImport(title)
}

/** The best metadata for a vehicle (cached download, else bundled). Never downloads. */
export async function paramMetaGet(systemId: number): Promise<ParamMetaResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return commands.paramMetaGet(systemId)
}

/** Downloads the metadata for the vehicle's firmware version, when the pilot asks. */
export async function paramMetaDownload(systemId: number): Promise<ParamMetaResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'no_vehicle' } }
  return commands.paramMetaDownload(systemId)
}
