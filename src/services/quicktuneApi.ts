import {
  commands,
  type QuickTuneError_Serialize,
  type QuickTuneOffer,
  type QuickTuneResult_Serialize,
  type QuickTuneScript,
} from '@/bindings'
import { isTauri } from './tauri'

export type { QuickTuneOffer, QuickTuneScript }
export type QuickTuneError = QuickTuneError_Serialize
export type QuickTuneResult = QuickTuneResult_Serialize

/** Which script fits a vehicle, and where it would come from. Downloads nothing. */
export async function quicktuneOffer(systemId: number): Promise<QuickTuneOffer> {
  if (!isTauri()) return { kind: 'unknown_firmware' }
  return commands.quicktuneOffer(systemId)
}

/** Downloads the script, checks it and stores it on the vehicle; one that is there only with `replace`. */
export async function quicktuneInstall(systemId: number, replace: boolean): Promise<QuickTuneResult> {
  if (!isTauri()) return { outcome: 'failed', error: { kind: 'vehicle', error: { kind: 'no_vehicle' } } }
  return commands.quicktuneInstall(systemId, replace)
}
