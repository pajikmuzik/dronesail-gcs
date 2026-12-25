import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { flushPromises } from '@vue/test-utils'
import type { VehicleInfo } from '@/services/gcsApi'
import type { ParamMetaResult } from '@/services/paramsApi'
import { vehicle } from '@/test/gcsFixtures'

const api = vi.hoisted(() => ({ paramMetaGet: vi.fn(), paramMetaDownload: vi.fn() }))
vi.mock('@/services/paramsApi', () => api)

const { useGcsStore } = await import('./gcs')
const { useParamMetaStore } = await import('./paramMeta')

const set = (version: string): ParamMetaResult => ({
  outcome: 'done',
  meta: { vehicle: 'copter', version, source: 'bundled', params: [] },
  matches_firmware: true,
  available_version: null,
})

function setVehicle(patch: Partial<VehicleInfo>) {
  const gcs = useGcsStore()
  gcs.snapshot = { ...gcs.snapshot, vehicles: [vehicle({ system_id: 1, ...patch })] }
}

beforeEach(() => {
  setActivePinia(createPinia())
  vi.resetAllMocks()
})

describe('parameter descriptions', () => {
  it('load once while telemetry keeps coming, and again for another firmware', async () => {
    api.paramMetaGet.mockResolvedValue(set('4.6'))
    setVehicle({ firmware_version: '4.6.0' })
    useParamMetaStore()
    for (const heartbeat_age_ms of [10, 20, 30]) {
      setVehicle({ firmware_version: '4.6.0', heartbeat_age_ms })
      await flushPromises()
    }
    expect(api.paramMetaGet).toHaveBeenCalledOnce()
    setVehicle({ firmware_version: '4.7.0' })
    await flushPromises()
    expect(api.paramMetaGet).toHaveBeenCalledTimes(2)
  })

  it('of another vehicle stay when a download ends after a switch', async () => {
    api.paramMetaGet.mockResolvedValue(set('4.6'))
    let finish: (result: ParamMetaResult) => void = () => {}
    api.paramMetaDownload.mockReturnValue(new Promise((resolve) => (finish = resolve)))
    setVehicle({ firmware_version: '4.6.0' })
    const store = useParamMetaStore()
    const done = store.download()
    setVehicle({ system_id: 2, firmware_version: '4.6.0' })
    await flushPromises()
    finish(set('4.7'))
    await done
    expect(store.info?.version).toBe('4.6')
  })

  it('keep the later answer when an earlier one arrives last', async () => {
    const answers: ((result: ParamMetaResult) => void)[] = []
    api.paramMetaGet.mockImplementation(() => new Promise((resolve) => answers.push(resolve)))
    setVehicle({ firmware_version: null })
    const store = useParamMetaStore()
    setVehicle({ firmware_version: '4.6.0' })
    await flushPromises()
    answers[1]!(set('4.6'))
    await flushPromises()
    answers[0]!(set('4.5'))
    await flushPromises()
    expect(store.info?.version).toBe('4.6')
  })
})
