import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, type EffectScope } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import type { MissionResult, VehicleInfo } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { usePlanStore } from '@/stores/plan'
import { telemetry, vehicle } from '@/test/gcsFixtures'
import { CMD } from './missionCommands'
import { homeItem, makeItem } from './planModel'
import { SYNC_DELAY_MS, SYNC_RETRY_MS, useMissionSync } from './useMissionSync'

const download = vi.fn<(id: number) => Promise<MissionResult>>()
const upload = vi.fn<() => Promise<MissionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  missionDownload: (id: number) => download(id),
  missionUpload: () => upload(),
}))

const AT = { lat: 47.2, lon: 8.6 }
/** What a read returns for a mission of `count` items: home comes first. */
const mission = (count: number): MissionResult => ({
  outcome: 'done',
  items: [
    homeItem(AT, 230),
    ...Array.from({ length: count }, () => makeItem(CMD.WAYPOINT, AT, 30, 'relative')),
  ],
  differences: [],
})
const failed: MissionResult = { outcome: 'failed', error: { kind: 'timed_out', seq: null } }

let age = 0
function setVehicle(total: number | null, patch: Partial<VehicleInfo> = {}) {
  const gcs = useGcsStore()
  const base = telemetry()
  gcs.snapshot = {
    ...gcs.snapshot,
    vehicles: [
      vehicle({
        system_id: 1,
        heartbeat_age_ms: ++age,
        telemetry: { ...base, mission: { ...base.mission!, total } },
        ...patch,
      }),
    ],
  }
}
/** Lets time pass with a new snapshot every 250 ms, as in the app. */
async function pass(ms: number, total: number | null, patch: Partial<VehicleInfo> = {}) {
  for (let t = 0; t < ms; t += 250) {
    setVehicle(total, patch)
    await vi.advanceTimersByTimeAsync(250)
  }
}

let scope: EffectScope
beforeEach(() => {
  vi.useFakeTimers()
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  setActivePinia(createPinia())
  download.mockReset()
  scope = effectScope()
})
afterEach(() => {
  scope.stop()
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('mission sync', () => {
  it('reads once while telemetry keeps coming', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(SYNC_DELAY_MS - 500, 2)
    expect(download).not.toHaveBeenCalled()
    await pass(60_000, 2)
    expect(download).toHaveBeenCalledOnce()
    expect(usePlanStore().vehicleList('mission')).toHaveLength(3)
  })

  it('reads again when one item was added elsewhere', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    download.mockResolvedValue(mission(3))
    await pass(5000, 3)
    expect(download).toHaveBeenCalledTimes(2)
    expect(usePlanStore().vehicleList('mission')).toHaveLength(4)
  })

  it('does not ask for ever when the count never fits', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(60_000, 7)
    expect(download).toHaveBeenCalledOnce()
  })

  it('notices a mission changed back after the app wrote one', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    // Written with the app: three items.
    upload.mockResolvedValue({ outcome: 'done', items: [], differences: [] })
    const plan = usePlanStore()
    for (let i = 0; i < 3; i++) plan.addPoint(AT)
    await plan.write('mission')
    await pass(5000, 3)
    expect(download).toHaveBeenCalledOnce()
    await pass(5000, 2)
    expect(download).toHaveBeenCalledTimes(2)
    expect(plan.vehicleList('mission')).toHaveLength(3)
  })

  it('notices a mission cleared elsewhere', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    download.mockResolvedValue(mission(0))
    await pass(60_000, null)
    expect(download).toHaveBeenCalledTimes(2)
    expect(usePlanStore().vehicleList('mission')).toHaveLength(1)
  })

  it('notices a mission cleared after a read that came before the first count', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, null)
    await pass(5000, 2)
    expect(download).toHaveBeenCalledOnce()
    await pass(5000, null)
    expect(download).toHaveBeenCalledTimes(2)
  })

  it('notices a count that changed during a read and then changed back', async () => {
    let finish: (result: MissionResult) => void = () => {}
    download.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    scope.run(() => useMissionSync())
    await pass(4000, 2)
    await pass(1000, 3)
    finish(mission(3))
    await pass(5000, 3)
    expect(download).toHaveBeenCalledOnce()
    download.mockResolvedValue(mission(2))
    await pass(5000, 2)
    expect(download).toHaveBeenCalledTimes(2)
  })

  it('tries again in time although the link keeps dropping out', async () => {
    download.mockResolvedValue(failed)
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    download.mockResolvedValue(mission(2))
    for (let i = 0; i < 4; i++) {
      await pass(1000, 2, { stale: true })
      await pass(9000, 2)
    }
    expect(download).toHaveBeenCalledTimes(2)
  })

  it('is content with a vehicle that never reports a count', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(60_000, null)
    expect(download).toHaveBeenCalledOnce()
  })

  it('reads again when a vehicle with the same id appears', async () => {
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    useGcsStore().snapshot = { ...useGcsStore().snapshot, vehicles: [] }
    await vi.advanceTimersByTimeAsync(1000)
    await pass(60_000, 2)
    expect(download).toHaveBeenCalledTimes(2)
  })

  it('does not blame a new vehicle for a read of the last one that failed', async () => {
    let fail: (result: MissionResult) => void = () => {}
    download.mockReturnValueOnce(new Promise((resolve) => (fail = resolve)))
    download.mockResolvedValue(mission(2))
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    await pass(1000, 2, { system_id: 2 })
    fail(failed)
    await pass(5000, 2, { system_id: 2 })
    expect(download.mock.calls).toEqual([[1], [2]])
  })

  it('tries a failed read again, but not at once', async () => {
    download.mockResolvedValue(failed)
    scope.run(() => useMissionSync())
    await pass(5000, 2)
    expect(download).toHaveBeenCalledOnce()
    await pass(SYNC_RETRY_MS, 2)
    expect(download).toHaveBeenCalledTimes(2)
    download.mockResolvedValue(mission(2))
    await pass(SYNC_RETRY_MS, 2)
    expect(download).toHaveBeenCalledTimes(3)
    await pass(60_000, 2)
    expect(download).toHaveBeenCalledTimes(3)
  })

  it('waits for another transfer and for a silent vehicle', async () => {
    download.mockResolvedValue(mission(2))
    const plan = usePlanStore()
    plan.transfer = { type: 'fence', kind: 'read' }
    scope.run(() => useMissionSync())
    await pass(10_000, 2)
    expect(download).not.toHaveBeenCalled()
    plan.transfer = null
    await nextTick()
    await pass(10_000, 2, { stale: true })
    expect(download).not.toHaveBeenCalled()
    await pass(5000, 2)
    expect(download).toHaveBeenCalledOnce()
  })
})
