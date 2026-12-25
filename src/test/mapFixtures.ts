import type { MapArea, OfflineMaps } from '@/services/offlineMapsApi'

export const mapArea = (patch: Partial<MapArea> = {}): MapArea => ({
  id: 'a1',
  name: 'Canberra',
  bounds: { west_deg: 149.02, south_deg: -35.37, east_deg: 149.24, north_deg: -35.19 },
  bytes: 15_325_548,
  downloaded_unix_s: 1_797_981_821,
  ...patch,
})

export const offlineMaps = (patch: Partial<OfflineMaps> = {}): OfflineMaps => ({
  areas: [],
  revision: 0,
  download: { state: 'idle' },
  ...patch,
})
