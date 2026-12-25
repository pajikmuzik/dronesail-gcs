import type { LinkConfig, LinkState, VehicleClass } from '@/services/gcsApi'

/** A readable name for a link; mirrors `gcs_core::core::default_link_name`. */
export function linkConfigName(config: LinkConfig): string {
  const base = (path: string) => path.split(/[/\\]/).pop() ?? path
  switch (config.kind) {
    case 'serial':
      return `${base(config.port)} · ${config.baud}`
    case 'udp_listen':
      return `UDP :${config.port}`
    case 'udp_connect':
      return `UDP ${config.host}:${config.port}`
    case 'tcp':
      return `TCP ${config.host}:${config.port}`
    case 'replay':
      return `Replay ${base(config.path)}`
  }
}

export type Tone = 'neutral' | 'ok' | 'warn' | 'bad' | 'accent'

export const LINK_STATE_TONE: Record<LinkState, Tone> = {
  disconnected: 'neutral',
  connecting: 'accent',
  awaiting_heartbeat: 'accent',
  connected: 'ok',
  link_lost: 'bad',
  reconnecting: 'warn',
}

/** i18n key of a vehicle class name. */
export function vehicleClassKey(vehicleClass: VehicleClass): string {
  return `vehicle.class.${vehicleClass}`
}

/** Bytes per second, compact: "830 B/s", "12.4 kB/s". `null` → "—". */
export function formatRate(bytesPerSecond: number | null): string {
  if (bytesPerSecond === null) return '—'
  if (bytesPerSecond < 1000) return `${Math.round(bytesPerSecond)} B/s`
  return `${(bytesPerSecond / 1000).toFixed(1)} kB/s`
}

/** File size, compact: "512 B", "3.2 MB". `null` → "—". */
export function formatBytes(bytes: number | null): string {
  if (bytes === null) return '—'
  if (bytes < 1000) return `${Math.round(bytes)} B`
  if (bytes < 1_000_000) return `${(bytes / 1000).toFixed(1)} kB`
  return `${(bytes / 1_000_000).toFixed(1)} MB`
}
