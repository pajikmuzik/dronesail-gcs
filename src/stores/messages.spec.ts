import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { StatusMessage } from '@/services/gcsApi'
import { useMessagesStore } from './messages'

function message(patch: Partial<StatusMessage>): StatusMessage {
  return {
    seq: 1,
    system_id: 1,
    component_id: 1,
    severity: 'info',
    text: 'EKF3 IMU0 is using GPS',
    count: 1,
    first_unix_ms: 1000,
    last_unix_ms: 1000,
    vehicle_boot_ms: null,
    ...patch,
  }
}

describe('messages store', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('lists newest first and moves an updated repeat to the top', () => {
    const store = useMessagesStore()
    store.ingest([
      message({ seq: 1, last_unix_ms: 1000 }),
      message({ seq: 2, text: 'Arming motors', last_unix_ms: 2000 }),
    ])
    expect(store.list.map((m) => m.seq)).toEqual([2, 1])
    store.ingest([message({ seq: 1, count: 2, last_unix_ms: 3000 })])
    expect(store.list.map((m) => m.seq)).toEqual([1, 2])
    expect(store.list[0]?.count).toBe(2)
  })

  it('finds a vehicle’s recent warnings for a refused command', () => {
    const store = useMessagesStore()
    store.ingest([
      message({ seq: 1, severity: 'critical', text: 'PreArm: Throttle below failsafe', last_unix_ms: 5000 }),
      message({ seq: 2, severity: 'info', text: 'GPS 1: detected', last_unix_ms: 5100 }),
      message({
        seq: 3,
        severity: 'critical',
        text: 'PreArm: other vehicle',
        system_id: 2,
        last_unix_ms: 5200,
      }),
      message({ seq: 4, severity: 'warning', text: 'old', last_unix_ms: 100 }),
    ])
    expect(store.problemsSince(1, 4000).map((m) => m.text)).toEqual(['PreArm: Throttle below failsafe'])
  })
})
