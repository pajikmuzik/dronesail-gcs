import { describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamResult } from '@/services/paramsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import ParamsReady from './ParamsReady.vue'

const download = vi.fn((): Promise<ParamResult> =>
  Promise.resolve({
    outcome: 'done',
    list: { system_id: 1, params: [], source: 'ftp', has_defaults: false, revision: 0, duration_ms: 1 },
  }),
)
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: () => download(),
  paramsGet: () => new Promise(() => {}),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

async function show(patch: Partial<VehicleInfo>) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle(patch)] }
  await flushPromises()
}

describe('ParamsReady', () => {
  it('reads the list once, although the next snapshots do not know of it yet', async () => {
    mountWithApp(ParamsReady)
    await show({ param_revision: null })
    await show({ param_revision: null, heartbeat_age_ms: 500 })
    await show({ param_revision: 0 })
    expect(download).toHaveBeenCalledTimes(1)
  })

  it('reads it again after a reboot in flight only once the vehicle is disarmed', async () => {
    mountWithApp(ParamsReady)
    await show({ param_revision: null })
    download.mockClear()
    await show({ param_revision: 0, reboots: 1, armed: true })
    expect(download).not.toHaveBeenCalled()
    await show({ param_revision: 0, reboots: 1 })
    expect(download).toHaveBeenCalledTimes(1)
  })
})
