import { Channel } from '@tauri-apps/api/core'
import {
  commands,
  type FirmwareBoard_Serialize,
  type FirmwareError,
  type FirmwareFileResult_Serialize,
  type FirmwareFile_Serialize,
  type FirmwareListResult_Serialize,
  type FirmwareList_Serialize,
  type FirmwareRelease,
  type FirmwareVehicle,
  type FlashError,
  type FlashRequest_Serialize,
  type FlashStage,
  type FlashStatus_Serialize,
} from '@/bindings'
import { isTauri } from './tauri'

export type { FirmwareError, FirmwareRelease, FirmwareVehicle, FlashError, FlashStage }
export type FirmwareBoard = FirmwareBoard_Serialize
export type FirmwareFile = FirmwareFile_Serialize
export type FirmwareFileResult = FirmwareFileResult_Serialize
export type FirmwareList = FirmwareList_Serialize
export type FirmwareListResult = FirmwareListResult_Serialize
export type FlashRequest = FlashRequest_Serialize
export type FlashStatus = FlashStatus_Serialize

const NO_APP: FirmwareError = { kind: 'file', message: 'Firmware needs the desktop app.' }

/** ArduPilot's list as last downloaded; never goes online. */
export async function firmwareList(): Promise<FirmwareListResult> {
  return isTauri() ? commands.firmwareList() : { outcome: 'done', list: null }
}

/** Downloads ArduPilot's list. */
export async function firmwareListUpdate(): Promise<FirmwareListResult> {
  return isTauri() ? commands.firmwareListUpdate() : { outcome: 'failed', error: NO_APP }
}

/** What is published for one board: by vehicle type, the newest first. */
export async function firmwareReleases(platform: string): Promise<FirmwareRelease[]> {
  return isTauri() ? commands.firmwareReleases(platform) : []
}

/** Downloads a release and checks it. */
export async function firmwareDownload(path: string): Promise<FirmwareFileResult> {
  return isTauri() ? commands.firmwareDownload(path) : { outcome: 'failed', error: NO_APP }
}

/** Asks for an `.apj` file and checks it. */
export async function firmwarePick(title: string): Promise<FirmwareFileResult> {
  return isTauri() ? commands.firmwarePick(title) : { outcome: 'failed', error: NO_APP }
}

/** Starts a flash or a test run the pilot has confirmed; answers why it did not start. */
export async function firmwareFlash(request: FlashRequest): Promise<FlashError | null> {
  if (!isTauri()) return { kind: 'core', message: 'Firmware needs the desktop app.' }
  return commands.firmwareFlash(request)
}

/** Stops a flash that has not erased anything yet. */
export async function firmwareFlashCancel(): Promise<void> {
  if (isTauri()) await commands.firmwareFlashCancel()
}

/** The pilot has seen how the flash ended. */
export async function firmwareFlashDismiss(): Promise<void> {
  if (isTauri()) await commands.firmwareFlashDismiss()
}

/** Follows the flash, starting with where it is now. */
export async function subscribeFlash(onStatus: (status: FlashStatus) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<FlashStatus>()
  channel.onmessage = onStatus
  await commands.subscribeFlash(channel)
}
