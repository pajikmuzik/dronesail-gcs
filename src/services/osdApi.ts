import { commands, type OsdMenuError_Serialize, type OsdMenuResult_Serialize } from '@/bindings'
import type { OsdMenuKind, OsdMenuLine } from '@/bindings'
import { isTauri } from './tauri'

export type { OsdMenuKind, OsdMenuLine }
export type OsdMenuResult = OsdMenuResult_Serialize
export type OsdMenuError = OsdMenuError_Serialize

const notConnected: OsdMenuResult = { outcome: 'failed', error: { kind: 'no_vehicle' } }

/** Reads the nine lines of an OSD parameter menu (screen 5 or 6). */
export async function osdMenuRead(systemId: number, screen: number): Promise<OsdMenuResult> {
  if (!isTauri()) return notConnected
  return commands.osdMenuRead(systemId, screen)
}

/**
 * Puts a parameter on a menu line and resolves once the vehicle reads it
 * back. Only call it after the pilot confirmed the change. `held`: with the
 * hold; without it the core writes only to a disarmed vehicle (ADR 0028).
 */
export async function osdMenuSet(
  systemId: number,
  screen: number,
  line: number,
  to: OsdMenuLine,
  held: boolean,
): Promise<OsdMenuResult> {
  if (!isTauri()) return notConnected
  return commands.osdMenuSet(systemId, screen, line, to, held)
}
