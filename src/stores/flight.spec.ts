import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { ActionResult } from '@/services/gcsApi'
import { useToastStore } from '@/ui/toasts'
import { useMessagesStore } from './messages'
import { REASON_WAIT_MS, useFlightStore } from './flight'

const vehicleAction = vi.fn<() => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: () => vehicleAction(),
}))

describe('flight store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    vehicleAction.mockReset()
  })
  afterEach(() => vi.useRealTimers())

  it('reports an accepted action', async () => {
    vehicleAction.mockResolvedValue({ outcome: 'accepted' })
    expect(await useFlightStore().run(1, { kind: 'land' }, 'Land')).toBe(true)
    expect(useToastStore().items[0]).toMatchObject({ tone: 'ok', title: 'Land: accepted' })
  })

  it('attaches the vehicle’s own reason to a refusal', async () => {
    vehicleAction.mockImplementation(async () => {
      useMessagesStore().ingest([
        {
          seq: 9,
          system_id: 1,
          component_id: 1,
          severity: 'critical',
          text: 'PreArm: Battery 1 below minimum',
          count: 1,
          first_unix_ms: Date.now(),
          last_unix_ms: Date.now(),
          vehicle_boot_ms: null,
        },
      ])
      return { outcome: 'rejected', command: 'COMPONENT_ARM_DISARM', result: 'failed' }
    })
    const flight = useFlightStore()
    const done = flight.run(1, { kind: 'arm' }, 'Arm')
    expect(flight.pending.has('arm')).toBe(true)
    await vi.advanceTimersByTimeAsync(REASON_WAIT_MS)
    expect(await done).toBe(false)
    expect(flight.pending.size).toBe(0)
    expect(useToastStore().items[0]).toMatchObject({
      tone: 'bad',
      title: 'Arm: refused by the vehicle',
      description: 'PreArm: Battery 1 below minimum',
    })
  })

  it('names the command when the vehicle gives no reason, and explains timeouts', async () => {
    vehicleAction.mockResolvedValueOnce({ outcome: 'rejected', command: 'NAV_TAKEOFF', result: 'denied' })
    const flight = useFlightStore()
    const done = flight.run(1, { kind: 'takeoff', alt_rel_m: 10 }, 'Takeoff')
    await vi.advanceTimersByTimeAsync(REASON_WAIT_MS)
    await done
    expect(useToastStore().items[0]?.description).toBe('NAV_TAKEOFF: denied')

    vehicleAction.mockResolvedValueOnce({ outcome: 'timed_out', command: 'COMPONENT_ARM_DISARM' })
    await flight.run(1, { kind: 'emergency_stop' }, 'Emergency stop')
    expect(useToastStore().items[1]).toMatchObject({
      tone: 'bad',
      title: 'Emergency stop: no answer from the vehicle',
    })

    vehicleAction.mockResolvedValueOnce({ outcome: 'unavailable', reason: 'not_armed' })
    await flight.run(1, { kind: 'fly_to', lat_deg: 49, lon_deg: 16, alt_rel_m: 20 }, 'Fly here')
    expect(useToastStore().items[2]).toMatchObject({ tone: 'warn', description: 'Arm the vehicle first.' })
  })
})
