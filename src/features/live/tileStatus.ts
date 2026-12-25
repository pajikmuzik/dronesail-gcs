import type { GpsFix, VehicleTelemetry } from '@/services/gcsApi'

export type TileStatus = 'ok' | 'warn' | 'bad' | undefined

/** Below this remaining charge the battery tile warns / alarms. */
export const BATTERY_WARN_PCT = 35
export const BATTERY_BAD_PCT = 20
/** Below this there is no battery, or its voltage is not measured. */
export const BATTERY_MIN_V = 3
/** ArduPilot's vibration guidance: under 30 m/s² is fine, over 60 is a problem. */
export const VIBRATION_WARN_MPS2 = 30
export const VIBRATION_BAD_MPS2 = 60
/** HDOP above this is a poor position. */
export const HDOP_WARN = 2

const FIX_RANK: Record<GpsFix, number> = {
  no_gps: 0,
  no_fix: 1,
  fix2d: 2,
  fix3d: 3,
  dgps: 4,
  rtk_float: 5,
  rtk_fixed: 6,
  static: 3,
  ppp: 4,
}

export function gpsStatus(gps: VehicleTelemetry['gps']): TileStatus {
  if (!gps) return undefined
  const rank = FIX_RANK[gps.fix]
  if (rank < 2) return 'bad'
  if (rank < 3 || (gps.hdop !== null && gps.hdop > HDOP_WARN)) return 'warn'
  return 'ok'
}

/**
 * ArduPilot counts the charge down from full, whatever the voltage. Without
 * a battery it still reports about 90 %, so only a voltage that some battery
 * could have (one empty LiPo cell or more) makes the charge good.
 */
export function batteryStatus(battery: VehicleTelemetry['battery']): TileStatus {
  const pct = battery?.remaining_pct
  if (pct === null || pct === undefined) return undefined
  if (pct < BATTERY_BAD_PCT) return 'bad'
  if (pct < BATTERY_WARN_PCT) return 'warn'
  if (battery?.voltage_v != null && battery.voltage_v < BATTERY_MIN_V) return undefined
  return 'ok'
}

export function vibrationStatus(vibration: VehicleTelemetry['vibration']): TileStatus {
  if (!vibration) return undefined
  const worst = Math.max(vibration.x_mps2 ?? 0, vibration.y_mps2 ?? 0, vibration.z_mps2 ?? 0)
  if (worst >= VIBRATION_BAD_MPS2) return 'bad'
  if (worst >= VIBRATION_WARN_MPS2) return 'warn'
  return 'ok'
}

/**
 * When a topic counts as stale: 2.5 intervals of its requested rate, at
 * least 1.5 s, and four times longer on a low-bandwidth link.
 */
export function staleAfter(periodMs: number, lowBandwidth: boolean): number {
  return Math.max(1500, periodMs * 2.5) * (lowBandwidth ? 4 : 1)
}
