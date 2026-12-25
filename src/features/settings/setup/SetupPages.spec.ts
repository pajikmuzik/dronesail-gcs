import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { emptySnapshot, type ActionRequest, type ActionResult, type VehicleInfo } from '@/services/gcsApi'
import type { ParamResult } from '@/services/paramsApi'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { createAppRouter } from '@/app/router'
import { useGcsStore } from '@/stores/gcs'
import { useMessagesStore } from '@/stores/messages'
import PrearmPage from './PrearmPage.vue'
import SensorsPage from './SensorsPage.vue'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
  flightModes: () =>
    Promise.resolve([
      { number: 0, name: 'STABILIZE' },
      { number: 2, name: 'ALT_HOLD' },
      { number: 5, name: 'LOITER' },
      { number: 6, name: 'RTL' },
    ]),
}))

const download = vi.fn<(id: number) => Promise<ParamResult>>()
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

/** Mounts a page with the app's router, which its links need. */
const mountPage = (page: Parameters<typeof mountWithApp>[0]) =>
  mountWithApp(page, { global: { plugins: [createAppRouter()] } })

function setVehicle(v: VehicleInfo | null) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
}

function health(prearm: 'passing' | 'failing' | 'checks_disabled' | null, unhealthy: string[] = []) {
  return {
    load_pct: 12.5,
    unhealthy,
    sensors: [
      { name: 'GPS', enabled: true, healthy: !unhealthy.includes('GPS') },
      { name: 'LOGGING', enabled: false, healthy: false },
    ],
    prearm,
    age_ms: 100,
  }
}

describe('PrearmPage', () => {
  beforeEach(() => vehicleAction.mockReset())

  it('asks for a vehicle when none is connected', async () => {
    const wrapper = mountPage(PrearmPage)
    setVehicle(null)
    await flushPromises()
    expect(wrapper.text()).toContain('No vehicle connected')
    expect(wrapper.get('[data-testid="prearm-check-now"]').attributes('disabled')).toBeDefined()
  })

  it('shows the failing state, the latest reasons and unhealthy sensors', async () => {
    const wrapper = mountPage(PrearmPage)
    setVehicle(vehicle({ telemetry: telemetry({ health: health('failing', ['GPS']) }) }))
    const now = Date.now()
    useMessagesStore().ingest([
      {
        seq: 1,
        system_id: 1,
        component_id: 1,
        severity: 'critical',
        text: 'PreArm: GPS 1: Bad fix',
        count: 1,
        first_unix_ms: now,
        last_unix_ms: now,
        vehicle_boot_ms: null,
      },
    ])
    await flushPromises()
    expect(wrapper.get('[data-testid="prearm-state"]').text()).toBe('Not ready to arm')
    expect(wrapper.get('[data-testid="prearm-reasons"]').text()).toContain('GPS 1: Bad fix')
    expect(wrapper.get('[data-testid="prearm-sensors"]').text()).toContain('GPS')
  })

  it('hides reasons once the checks pass', async () => {
    const wrapper = mountPage(PrearmPage)
    setVehicle(vehicle({ telemetry: telemetry({ health: health('passing') }) }))
    await flushPromises()
    expect(wrapper.get('[data-testid="prearm-state"]').text()).toBe('Ready to arm')
    expect(wrapper.find('[data-testid="prearm-reasons"]').exists()).toBe(false)
  })

  it('runs the checks on Check now', async () => {
    vehicleAction.mockResolvedValue({ outcome: 'accepted' })
    const wrapper = mountPage(PrearmPage)
    setVehicle(vehicle({ telemetry: telemetry({ health: health('failing') }) }))
    await flushPromises()
    await wrapper.get('[data-testid="prearm-check-now"]').trigger('click')
    await flushPromises()
    expect(vehicleAction).toHaveBeenCalledWith({ system_id: 1, action: { kind: 'run_prearm_checks' } })
  })

  it('does not offer Check now while armed', async () => {
    const wrapper = mountPage(PrearmPage)
    setVehicle(vehicle({ armed: true, telemetry: telemetry({ health: health('passing') }) }))
    await flushPromises()
    expect(wrapper.get('[data-testid="prearm-state"]').text()).toBe('Armed')
    const button = wrapper.get('[data-testid="prearm-check-now"]')
    expect(button.attributes('disabled')).toBeDefined()
    await button.trigger('click')
    expect(vehicleAction).not.toHaveBeenCalled()
  })
})

describe('SensorsPage', () => {
  it('lists each sensor with its state and shows unknown values as a dash', async () => {
    const wrapper = mountPage(SensorsPage)
    setVehicle(vehicle({ telemetry: telemetry({ health: health('failing', ['GPS']) }) }))
    await flushPromises()
    expect(wrapper.get('[data-sensor="GPS"]').text()).toContain('Unhealthy')
    expect(wrapper.get('[data-sensor="LOGGING"]').text()).toContain('Disabled')
    expect(wrapper.get('[data-testid="sensors-gps"]').text()).toContain('—')
  })
})
