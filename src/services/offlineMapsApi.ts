import { Channel } from '@tauri-apps/api/core'
import {
  commands,
  type MapArea as RawMapArea,
  type MapAreaError,
  type MapBounds as RawMapBounds,
  type MapDownload_Serialize,
  type MapEstimateResult_Serialize,
  type OfflineMaps_Serialize,
} from '@/bindings'
import { isTauri } from './tauri'

export type { MapAreaError }
/** Always numbers; the generated types allow `null` because JSON has no NaN. */
export type MapBounds = { [K in keyof RawMapBounds]: number }
export type MapArea = Omit<RawMapArea, 'bounds'> & { bounds: MapBounds }
export type MapDownload = MapDownload_Serialize
export type MapEstimateResult = MapEstimateResult_Serialize
export type OfflineMaps = Omit<OfflineMaps_Serialize, 'areas'> & { areas: MapArea[] }

const NO_APP: MapAreaError = { kind: 'file', message: 'Offline maps need the desktop app.' }

/** Asks the publisher how large an area is; downloads nothing. */
export async function mapAreaEstimate(bounds: MapBounds): Promise<MapEstimateResult> {
  return isTauri() ? commands.mapAreaEstimate(bounds) : { outcome: 'failed', error: NO_APP }
}

/** Starts a download; answers why it did not start. */
export async function mapAreaDownload(name: string, bounds: MapBounds): Promise<MapAreaError | null> {
  return isTauri() ? commands.mapAreaDownload(name, bounds) : NO_APP
}

export async function mapAreaCancel(): Promise<void> {
  if (isTauri()) await commands.mapAreaCancel()
}

/** The user has seen how the download ended. */
export async function mapAreaDismiss(): Promise<void> {
  if (isTauri()) await commands.mapAreaDismiss()
}

export async function mapAreaDelete(id: string): Promise<MapAreaError | null> {
  return isTauri() ? commands.mapAreaDelete(id) : NO_APP
}

/** Follows the areas and the download, starting with how they are now. */
export async function subscribeMaps(onMaps: (maps: OfflineMaps) => void): Promise<void> {
  if (!isTauri()) return
  const channel = new Channel<OfflineMaps_Serialize>()
  channel.onmessage = (maps) => onMaps(maps as OfflineMaps)
  await commands.subscribeMaps(channel)
}
