import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import type { Component } from 'vue'
import { emptySnapshot, type VehicleTelemetry } from '@/services/gcsApi'
import type { ParamResult } from '@/services/paramsApi'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import OpticalFlowPage from './OpticalFlowPage.vue'
import RangefinderPage from './RangefinderPage.vue'
import VisionPage from './VisionPage.vue'

const setPageStreams = vi.fn<(systemId: number, group: string, enabled: boolean) => Promise<void>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  setPageStreams: (systemId: number, group: string, enabled: boolean) =>
    setPageStreams(systemId, group, enabled),
}))

let values: Record<string, number> = {}
const list = (): ParamResult => ({
  outcome: 'done',
  list: {
    system_id: 1,
    params: Object.entries(values).map(([name, value], index) => ({
      name,
      value,
      param_type: 'float',
      index,
      default_value: null,
    })),
    source: 'ftp',
    has_defaults: false,
    revision: 0,
    duration_ms: 10,
  },
})
const download = vi.fn(() => Promise.resolve(list()))
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: () => download(),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

async function mountPage(page: Component, live: Partial<VehicleTelemetry> = {}) {
  const wrapper = mountWithApp(page)
  const show = async (patch: Partial<VehicleTelemetry>) => {
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ telemetry: telemetry(patch) })],
    }
    await flushPromises()
    await flushPromises()
  }
  await show(live)
  return { wrapper, show }
}

beforeEach(() => {
  setPageStreams.mockReset()
  setPageStreams.mockResolvedValue()
  download.mockClear()
  values = {}
})

describe('sensor type gate', () => {
  it('says when the firmware has no such sensor', async () => {
    values = { SOMETHING: 1 }
    const { wrapper } = await mountPage(VisionPage)
    expect(wrapper.find('[data-testid="sensor-missing"]').exists()).toBe(true)
  })

  it('shows only the type while there is no sensor', async () => {
    values = { VISO_TYPE: 0 }
    const { wrapper } = await mountPage(VisionPage)
    expect(wrapper.find('[data-testid="param-field-VISO_TYPE"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="sensor-off"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="vision-state"]').exists()).toBe(false)
  })

  it('offers to read the settings of a sensor that was turned on later', async () => {
    values = { VISO_TYPE: 1 }
    const { wrapper } = await mountPage(VisionPage)
    values = { VISO_TYPE: 1, VISO_DELAY_MS: 10 }
    await wrapper.get('[data-testid="sensor-read"]').trigger('click')
    await flushPromises()
    expect(download).toHaveBeenCalledTimes(2)
    expect(wrapper.find('[data-testid="param-field-VISO_DELAY_MS"]').exists()).toBe(true)
  })
})

describe('OpticalFlowPage', () => {
  it('holds its streams while open and shows "—" before data arrives', async () => {
    values = { FLOW_TYPE: 6, FLOW_FXSCALER: 0 }
    const { wrapper, show } = await mountPage(OpticalFlowPage)
    expect(setPageStreams).toHaveBeenCalledWith(1, 'ranging', true)
    expect(wrapper.get('[data-testid="flow-quality"]').text()).toContain('—')
    await show({
      optical_flow: {
        flow_radps: [0.1, 0],
        compensated_radps: [0, 0],
        quality: 180,
        ground_distance_m: 1.234,
        age_ms: 100,
      },
    })
    expect(wrapper.get('[data-testid="flow-quality"]').text()).toContain('180')
    expect(wrapper.get('[data-testid="flow-height"]').text()).toContain('1.23 m')
    wrapper.unmount()
    await flushPromises()
    expect(setPageStreams).toHaveBeenLastCalledWith(1, 'ranging', false)
  })
})

describe('RangefinderPage', () => {
  const range = (patch = {}) => ({
    index: 0,
    distance_m: 3.21,
    min_m: 0.2,
    max_m: 40,
    orientation: 25,
    quality_pct: null,
    signal_invalid: false,
    age_ms: 100,
    ...patch,
  })

  it('shows the distance and says when it is out of range or old', async () => {
    values = { RNGFND1_TYPE: 10, RNGFND1_MAX: 40, RNGFND1_ORIENT: 25 }
    const { wrapper, show } = await mountPage(RangefinderPage, { rangefinders: [range()] })
    const distance = () => wrapper.get('[data-testid="range-distance"]').text()
    expect(distance()).toContain('3.21 m')
    expect(distance()).toContain('In range')
    expect(wrapper.get('[data-testid="range-quality"]').text()).toContain('—')
    await show({ rangefinders: [range({ distance_m: 55 })] })
    expect(distance()).toContain('Out of range')
    await show({ rangefinders: [range({ age_ms: 9000 })] })
    expect(distance()).toContain('No fresh data')
  })

  it('names the instances set up, the tenth included', async () => {
    values = { RNGFND1_TYPE: 0, RNGFND2_TYPE: 10, RNGFNDA_TYPE: 1 }
    const { wrapper } = await mountPage(RangefinderPage)
    expect(wrapper.get('[data-testid="range-in-use"]').text()).toBe('Set up: 2, 10')
    expect(wrapper.find('[data-testid="sensor-off"]').exists()).toBe(true)
  })
})
