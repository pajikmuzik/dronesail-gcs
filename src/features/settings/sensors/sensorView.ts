import type { VehicleTelemetry } from '@/services/gcsApi'
import type { ChartSeries } from '../shared/LiveChart.vue'
import type { DeviceId } from '../shared/decodeDeviceId'

type Translate = (key: string, values?: Record<string, unknown>) => string

/** A decoded device in one line: "IST8310 · I2C bus 2, 0x0E", "DroneCAN node 125, sensor 1". */
export function deviceText(id: DeviceId, t: Translate): string {
  // A DroneCAN device type is a sensor index, not a chip: the bus says it all.
  if (id.busType === 'dronecan') return busText(id, t)
  return `${id.device ?? t('sensors.device.unknownType', { type: id.devtype })} · ${busText(id, t)}`
}

/** Where a device sits, without the chip name. */
export function busText(id: DeviceId, t: Translate): string {
  const hex = `0x${id.address.toString(16).toUpperCase().padStart(2, '0')}`
  switch (id.busType) {
    case 'i2c':
      return t('sensors.device.i2c', { bus: id.bus, address: hex })
    case 'spi':
      return t('sensors.device.spi', { bus: id.bus, address: id.address })
    case 'dronecan':
      return t('sensors.device.dronecan', { bus: id.bus + 1, node: id.address, sensor: id.devtype })
    case 'sitl':
      return t('sensors.device.sitl')
    default:
      return t(`sensors.device.bus.${id.busType}`)
  }
}

export type SensorState = 'healthy' | 'unhealthy' | 'disabled' | 'unknown'

/** What the vehicle says about one sensor in `SYS_STATUS` (`OPTICAL_FLOW`, `VISION_POSITION`, …). */
export function sensorState(health: VehicleTelemetry['health'], name: string): SensorState {
  const sensor = health?.sensors.find((s) => s.name === name)
  if (!sensor) return 'unknown'
  return !sensor.enabled ? 'disabled' : sensor.healthy ? 'healthy' : 'unhealthy'
}
export const SENSOR_TONE = {
  healthy: 'ok',
  unhealthy: 'bad',
  disabled: undefined,
  unknown: undefined,
} as const

/** Per-compass parameters; the first compass has no number in its names. */
export const COMPASS_PARAMS = {
  devId: ['COMPASS_DEV_ID', 'COMPASS_DEV_ID2', 'COMPASS_DEV_ID3'],
  external: ['COMPASS_EXTERNAL', 'COMPASS_EXTERN2', 'COMPASS_EXTERN3'],
  use: ['COMPASS_USE', 'COMPASS_USE2', 'COMPASS_USE3'],
  orient: ['COMPASS_ORIENT', 'COMPASS_ORIENT2', 'COMPASS_ORIENT3'],
} as const

/** Requested periods of the sensor messages (`gcs-core` streams, normal profile). */
export const IMU_PERIOD_MS = 200
export const GPS_PERIOD_MS = 500
/** `DISTANCE_SENSOR` and `OPTICAL_FLOW`. */
export const RANGING_PERIOD_MS = 200
/** 30 s of history at the 4 Hz snapshot rate. */
export const HISTORY_SAMPLES = 120

/** Body axes and their chart colours, always in this order. */
export const AXES = [
  { key: 'x', color: 'chart-1' },
  { key: 'y', color: 'chart-2' },
  { key: 'z', color: 'chart-3' },
] as const

type Triple = readonly (number | null)[]

/** One chart series per body axis from a history of x/y/z samples. */
export function axisSeries(history: readonly (Triple | null)[], t: (key: string) => string): ChartSeries[] {
  return AXES.map((axis, i) => ({
    key: axis.key,
    label: t(`sensors.axis.${axis.key}`),
    color: axis.color,
    values: history.map((s) => s?.[i] ?? null),
  }))
}

/** Length of a vector; `null` when any component is unknown. */
export function magnitude(v: Triple | null | undefined): number | null {
  if (!v || v.some((c) => c === null || !Number.isFinite(c))) return null
  return Math.hypot(...(v as number[]))
}

/** A fixed-point number or "—". */
export function fixed(v: number | null | undefined, digits: number): string {
  return v === null || v === undefined || !Number.isFinite(v) ? '—' : v.toFixed(digits)
}
