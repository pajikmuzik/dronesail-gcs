import type { LogSummary } from '@/services/logsApi'

/** A short flight, for tests. */
export function logSummary(overrides: Partial<LogSummary> = {}): LogSummary {
  return {
    name: 'flight.bin',
    format: 'dataflash',
    size_bytes: 1000,
    duration_s: 100,
    start_unix_ms: null,
    vehicle_class: 'copter',
    firmware: 'ArduCopter V4.7.0',
    damaged_bytes: 0,
    messages: [
      {
        name: 'ATT',
        count: 1000,
        fields: ['DesRoll', 'Roll', 'DesPitch', 'Pitch', 'DesYaw', 'Yaw'].map((name) => ({
          name,
          unit: 'deg',
        })),
      },
      { name: 'POS', count: 1000, fields: [{ name: 'RelHomeAlt', unit: 'm' }] },
      { name: 'VIBE', count: 1000, fields: [{ name: 'Clip', unit: null }] },
    ],
    modes: [
      { span: { start_s: 0, end_s: 40 }, number: 4, name: 'GUIDED' },
      { span: { start_s: 40, end_s: 100 }, number: 6, name: 'RTL' },
    ],
    armed: [{ start_s: 5, end_s: 80 }],
    events: [],
    track: [],
    ...overrides,
  }
}
