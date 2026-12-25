import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { defineComponent, h, type Component } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamResult } from '@/services/paramsApi'
import { gps, link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp as mountInApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import CompassPage from './CompassPage.vue'
import GpsPage from './GpsPage.vue'
import HwIdPage from './HwIdPage.vue'
import ImuPage from './ImuPage.vue'

/** With a router: the calibration pages guard against leaving. */
function mountWithApp(page: Component, options: { props?: Record<string, unknown> } = {}) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: { render: () => null } }],
  })
  return mountInApp(page, { ...options, global: { plugins: [router] } })
}

const setSensorStreams = vi.fn<(systemId: number, enabled: boolean) => Promise<void>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  setPageStreams: (systemId: number, group: string, enabled: boolean) =>
    group === 'sensors' ? setSensorStreams(systemId, enabled) : Promise.resolve(),
}))

let paramValues: Record<string, number> = {}
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: () => Promise.resolve(paramsResult(paramValues)),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

function paramsResult(values: Record<string, number>): ParamResult {
  return {
    outcome: 'done',
    list: {
      system_id: 1,
      params: Object.entries(values).map(([name, value], index) => ({
        name,
        value,
        param_type: 'int32',
        index,
        default_value: null,
      })),
      source: 'ftp',
      has_defaults: false,
      revision: 0,
      duration_ms: 10,
    },
  }
}

function setVehicle(v: VehicleInfo | null) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
}

/** IMU 1 at rest: 1 g down, still gyro, 45.12 °C. */
const imuAtRest = (patch = {}) => ({
  index: 0,
  accel_mps2: [0, 0, -9.80665] as [number, number, number],
  gyro_radps: [0, 0, 0] as [number, number, number],
  temperature_c: 45.12,
  age_ms: 100,
  ...patch,
})

/** Renders the named sensor pages side by side, so a test can open and close them. */
const PAGES = { imu: ImuPage, compass: CompassPage }
const Pages = defineComponent({
  props: { pages: { type: Array as () => (keyof typeof PAGES)[], required: true } },
  setup: (props) => () =>
    h(
      'div',
      props.pages.map((p) => h(PAGES[p], { key: p })),
    ),
})

beforeEach(() => {
  setSensorStreams.mockReset()
  setSensorStreams.mockResolvedValue()
  paramValues = {}
})

describe('ImuPage', () => {
  it('asks for a vehicle when none is connected, and requests no streams', async () => {
    const wrapper = mountWithApp(ImuPage)
    await flushPromises()
    expect(wrapper.text()).toContain('No vehicle connected')
    expect(setSensorStreams).not.toHaveBeenCalled()
  })

  it('shows live accelerometer values and holds the sensor streams while open', async () => {
    const wrapper = mountWithApp(ImuPage)
    setVehicle(vehicle())
    await flushPromises()
    expect(setSensorStreams).toHaveBeenCalledWith(1, true)
    setVehicle(vehicle({ telemetry: telemetry({ imus: [imuAtRest()] }) }))
    await flushPromises()
    expect(wrapper.get('[data-testid="imu-status"]').text()).toBe('Temperature 45.1 °C')
    expect(wrapper.text()).toContain('-9.81')
    wrapper.unmount()
    await flushPromises()
    expect(setSensorStreams).toHaveBeenLastCalledWith(1, false)
    expect(setSensorStreams).toHaveBeenCalledTimes(2)
  })

  it('says when the IMU is missing or its data is old', async () => {
    const wrapper = mountWithApp(ImuPage)
    setVehicle(vehicle())
    await flushPromises()
    await flushPromises()
    expect(wrapper.get('[data-testid="imu-status"]').text()).toBe('No data from this IMU')
    setVehicle(vehicle({ telemetry: telemetry({ imus: [imuAtRest({ age_ms: 5000 })] }) }))
    await flushPromises()
    expect(wrapper.get('[data-testid="imu-status"]').text()).toContain('No fresh data')
    // A stale sample is not drawn again: the chart still waits for data.
    expect(wrapper.text()).toContain('Waiting for data')
  })

  it('shares the streams between open pages and releases them with the last one', async () => {
    const wrapper = mountWithApp(Pages, { props: { pages: ['imu', 'compass'] } })
    setVehicle(vehicle())
    await flushPromises()
    expect(setSensorStreams.mock.calls).toEqual([[1, true]])
    await wrapper.setProps({ pages: ['compass'] })
    expect(setSensorStreams.mock.calls).toEqual([[1, true]])
    await wrapper.setProps({ pages: [] })
    await flushPromises()
    expect(setSensorStreams.mock.calls).toEqual([
      [1, true],
      [1, false],
    ])
  })
})

describe('sensor page switch', () => {
  it('keeps the streams on when one sensor page replaces another', async () => {
    const wrapper = mountWithApp(Pages, { props: { pages: ['imu'] } })
    setVehicle(vehicle())
    await flushPromises()
    await wrapper.setProps({ pages: ['compass'] })
    await flushPromises()
    expect(setSensorStreams.mock.calls).toEqual([[1, true]])
  })
})

describe('CompassPage', () => {
  it('lists compasses with their decoded device and live field', async () => {
    paramValues = { COMPASS_DEV_ID: 97539, COMPASS_USE: 1, COMPASS_EXTERNAL: 1, COMPASS_DEV_ID2: 0 }
    const wrapper = mountWithApp(CompassPage)
    setVehicle(vehicle())
    await flushPromises()
    setVehicle(
      vehicle({ telemetry: telemetry({ compasses: [{ index: 0, field_ut: [20, -5, 40], age_ms: 100 }] }) }),
    )
    await flushPromises()
    const row = wrapper.get('[data-testid="compass-row-0"]').text()
    expect(row).toContain('DroneCAN bus 1, node 125, sensor 1')
    expect(row).toContain('Yes')
    expect(row).toContain('45.0 µT')
    // Empty slots stay as rows, so the table does not grow when data arrives.
    expect(wrapper.get('[data-testid="compass-row-1"]').text()).toContain('None fitted')
    expect(wrapper.get('[data-testid="compass-row-2"]').text()).toContain('None fitted')
  })
})

describe('GpsPage', () => {
  it('shows fix, satellites and position, and "—" for what the receiver does not report', async () => {
    const wrapper = mountWithApp(GpsPage)
    setVehicle(vehicle({ telemetry: telemetry({ gps: gps() }) }))
    await flushPromises()
    await flushPromises()
    expect(wrapper.get('[data-testid="gps-stat-fix"]').text()).toContain('3D fix')
    expect(wrapper.get('[data-testid="gps-stat-sats"]').text()).toContain('12')
    expect(wrapper.get('[data-testid="gps-stat-hdop"]').text()).toContain('0.80')
    expect(wrapper.get('[data-testid="gps-stat-hacc"]').text()).toContain('—')
    expect(wrapper.get('[data-testid="gps-pos-lat"]').text()).toBe('-35.3632000')
    expect(wrapper.get('[data-testid="gps-pos-course"]').text()).toBe('—')
  })

  it('says GPS 2 is off instead of showing an empty receiver', async () => {
    paramValues = { GPS1_TYPE: 1, GPS2_TYPE: 0 }
    const wrapper = mountWithApp(GpsPage)
    setVehicle(vehicle({ telemetry: telemetry({ gps: gps() }) }))
    await flushPromises()
    await flushPromises()
    const second = wrapper.findAll('button').find((b) => b.text() === 'GPS 2')
    await second!.trigger('mousedown')
    await second!.trigger('click')
    await flushPromises()
    expect(wrapper.get('[data-testid="gps-off"]').text()).toContain('GPS 2 is turned off.')
    expect(wrapper.find('[data-testid="gps-stat-fix"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="param-field-GPS2_TYPE"]').exists()).toBe(true)
  })
})

describe('HwIdPage', () => {
  it('groups the decoded sensor IDs and leaves empty slots out', async () => {
    paramValues = { INS_ACC_ID: 2753028, INS_ACC2_ID: 0, COMPASS_DEV_ID: 97539, BARO1_DEVID: 65540 }
    const wrapper = mountWithApp(HwIdPage)
    setVehicle(vehicle())
    await flushPromises()
    await flushPromises()
    expect(wrapper.get('[data-testid="hwid-group-accel"]').text()).toContain('Accelerometers (1)')
    expect(wrapper.get('[data-testid="hwid-INS_ACC_ID"]').text()).toContain('SITL')
    expect(wrapper.find('[data-testid="hwid-INS_ACC2_ID"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="hwid-COMPASS_DEV_ID"]').text()).toContain('DroneCAN sensor')
    expect(wrapper.get('[data-testid="hwid-BARO1_DEVID"]').text()).toContain('65540 (0x010004)')
    expect(wrapper.find('[data-testid="hwid-group-gyro"]').exists()).toBe(false)
  })
})
