import { Channel } from '@tauri-apps/api/core'
import {
  commands,
  type InspectedDetail_Serialize,
  type InspectedMessage_Serialize,
  type InspectedSource_Serialize,
  type InspectorSnapshot_Serialize,
  type MessageKey,
} from '@/bindings'
import { isTauri } from './tauri'

export type { FieldValue, MessageField, MessageKey } from '@/bindings'
export type InspectedMessage = InspectedMessage_Serialize
export type InspectedSource = InspectedSource_Serialize
export type InspectedDetail = InspectedDetail_Serialize
export type InspectorSnapshot = InspectorSnapshot_Serialize

/**
 * Watches the MAVLink traffic: calls `onSnapshot` 4 times a second until the
 * returned function is called. Counting starts from zero. Outside Tauri
 * nothing is connected, so nothing is sent.
 */
export async function openInspector(
  onSnapshot: (snapshot: InspectorSnapshot) => void,
): Promise<() => Promise<void>> {
  if (!isTauri()) return () => Promise.resolve()
  const channel = new Channel<InspectorSnapshot>()
  channel.onmessage = onSnapshot
  const session = await commands.openInspector(channel)
  return async () => {
    channel.onmessage = () => {}
    await commands.closeInspector(session)
  }
}

/** Picks the message whose fields the snapshots carry. */
export async function inspectMessage(key: MessageKey | null): Promise<void> {
  if (isTauri()) await commands.inspectMessage(key)
}

/** Counts from zero again. */
export async function clearInspector(): Promise<void> {
  if (isTauri()) await commands.clearInspector()
}
