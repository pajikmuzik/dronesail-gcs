import { Channel } from '@tauri-apps/api/core'
import {
  commands,
  type UpdateBlocker,
  type UpdateError,
  type UpdateState_Serialize,
  type UpdateStatus_Serialize,
  type UpdateWay,
} from '@/bindings'
import { isTauri } from './tauri'

export type { UpdateBlocker, UpdateError, UpdateWay }
export type UpdateState = UpdateState_Serialize
export type UpdateStatus = UpdateStatus_Serialize

/** Asks GitHub for the newest version. */
export async function updateCheck(): Promise<void> {
  if (isTauri()) await commands.updateCheck()
}

/** Downloads the version the last check found. */
export async function updateDownload(): Promise<void> {
  if (isTauri()) await commands.updateDownload()
}

export async function updateCancel(): Promise<void> {
  if (isTauri()) await commands.updateCancel()
}

/** Installs the downloaded version and starts the app again. */
export async function updateInstall(): Promise<void> {
  if (isTauri()) await commands.updateInstall()
}

/** Starts the app again when the update is already in place. */
export async function updateRestart(): Promise<void> {
  if (isTauri()) await commands.updateRestart()
}

/** Opens the page of the newest version in the browser. */
export async function openReleasePage(): Promise<void> {
  if (isTauri()) await commands.openReleasePage()
}

/** Follows the updates, starting with where they are now. */
export async function subscribeUpdates(onState: (state: UpdateState) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<UpdateState>()
  channel.onmessage = onState
  await commands.subscribeUpdates(channel)
}
