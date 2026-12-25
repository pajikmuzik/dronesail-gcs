import {
  commands,
  type FileChange,
  type FileChangeResult_Serialize,
  type FileDownloadResult_Serialize,
  type FileError_Serialize,
  type FileListResult_Serialize,
  type LocalFolder_Serialize,
  type LocalPick,
  type VehicleFile_Serialize,
} from '@/bindings'
import { isTauri } from './tauri'

export type { FileChange, LocalPick }
export type VehicleFile = VehicleFile_Serialize
export type FileError = FileError_Serialize
export type FileListResult = FileListResult_Serialize
export type FileChangeResult = FileChangeResult_Serialize
export type FileDownloadResult = FileDownloadResult_Serialize
export type LocalFolder = LocalFolder_Serialize

const NO_VEHICLE: FileError = { kind: 'no_vehicle' }

/** Reads one folder. Allowed while armed; everything else here is not. */
export async function vehicleFiles(systemId: number, path: string): Promise<FileListResult> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE }
  return commands.vehicleFiles(systemId, path)
}

/** Reads everything inside some folders, at any depth. */
export async function vehicleFilesSearch(systemId: number, folders: string[]): Promise<FileListResult> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE }
  return commands.vehicleFilesSearch(systemId, folders)
}

/** Deletes, renames or makes folders. */
export async function vehicleFilesChange(systemId: number, change: FileChange): Promise<FileChangeResult> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE, done: 0 }
  return commands.vehicleFilesChange(systemId, change)
}

/** Stops the file request running with a vehicle. */
export async function vehicleFilesCancel(systemId: number): Promise<void> {
  if (isTauri()) await commands.vehicleFilesCancel(systemId)
}

/** Asks for the folder downloads go to; `null` if the pilot cancels. */
export async function localFolderPick(title: string): Promise<LocalPick | null> {
  return isTauri() ? commands.localFolderPick(title) : null
}

/** Makes a folder in the picked one, with the folders `inside` it; one that is there is left alone. */
export async function localFolderMake(
  folderId: number,
  name: string,
  inside: string[][],
): Promise<LocalFolder> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE }
  return commands.localFolderMake(folderId, name, inside)
}

/** Asks for files to upload; none if the pilot cancels. */
export async function localFilesPick(title: string): Promise<LocalPick[]> {
  return isTauri() ? commands.localFilesPick(title) : []
}

/** Downloads a file into the picked folder; `names` are the folders below it and the file. */
export async function vehicleFileDownload(
  systemId: number,
  path: string,
  folderId: number,
  names: string[],
): Promise<FileDownloadResult> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE }
  return commands.vehicleFileDownload(systemId, path, folderId, names)
}

/** Stores a picked file on the vehicle and checks it there. */
export async function vehicleFileUpload(
  systemId: number,
  fileId: number,
  path: string,
  replace: boolean,
): Promise<FileChangeResult> {
  if (!isTauri()) return { outcome: 'failed', error: NO_VEHICLE, done: 0 }
  return commands.vehicleFileUpload(systemId, fileId, path, replace)
}
