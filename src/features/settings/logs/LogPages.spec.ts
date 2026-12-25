import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import type { Component } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import type { ListedLog, SavedLog } from '@/services/logsApi'
import type { VehicleInfo } from '@/services/gcsApi'
import { mountWithApp } from '@/test/utils'
import { vehicle } from '@/test/gcsFixtures'
import { logSummary } from '@/test/logFixtures'

const api = vi.hoisted(() => ({
  vehicleLogs: vi.fn(),
  vehicleLogDownload: vi.fn(),
  vehicleLogsCancel: vi.fn(async () => undefined),
  savedLogs: vi.fn(),
  logOpenSaved: vi.fn(),
  logOpenFile: vi.fn(),
  logClose: vi.fn(async () => undefined),
}))
vi.mock('@/services/logsApi', () => api)

const { useGcsStore } = await import('@/stores/gcs')
const { useLogViewStore } = await import('@/stores/logView')
const { default: VehicleLogsPage } = await import('./VehicleLogsPage.vue')
const { default: SavedLogsPage } = await import('./SavedLogsPage.vue')

const listed = (id: number, size_bytes: number): ListedLog => ({
  log: { id, time_utc_s: null, size_bytes },
  file_name: `sys1-log${id}.bin`,
})
const file = (file_name: string, size_bytes: number): SavedLog => ({
  file_name,
  format: 'dataflash',
  size_bytes,
  modified_unix_ms: 1_700_000_000_000,
})

function setVehicle(patch: Partial<VehicleInfo> | null) {
  const gcs = useGcsStore()
  gcs.snapshot = { ...gcs.snapshot, vehicles: patch ? [vehicle({ system_id: 1, ...patch })] : [] }
}

async function mountPage(page: Component, patch: Partial<VehicleInfo> | null = {}) {
  const empty = { template: '<p />' }
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: empty },
      { path: '/log', name: 'log', component: empty },
      { path: '/other', component: empty },
    ],
  })
  await router.push('/')
  const wrapper = mountWithApp(page, { global: { plugins: [router] } })
  setVehicle(patch)
  await flushPromises()
  const get = (id: string) => wrapper.get(`[data-testid="${id}"]`)
  return { wrapper, router, get }
}

enableAutoUnmount(afterEach)
beforeEach(() => {
  vi.resetAllMocks()
  api.vehicleLogs.mockResolvedValue({ outcome: 'done', logs: [listed(6, 2000), listed(5, 1000)] })
  api.savedLogs.mockResolvedValue([file('sys1-log5.bin', 1000)])
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 1, summary: logSummary() })
})

describe('Logs on the vehicle', () => {
  it('asks nothing of an armed vehicle and reads the list after it disarms', async () => {
    const { wrapper } = await mountPage(VehicleLogsPage, { armed: true })
    expect(wrapper.find('[data-testid="logs-armed"]').exists()).toBe(true)
    expect(api.vehicleLogs).not.toHaveBeenCalled()
    setVehicle({ armed: false })
    await flushPromises()
    expect(wrapper.find('[data-testid="logs-armed"]').exists()).toBe(false)
    expect(api.vehicleLogs).toHaveBeenCalledOnce()
    expect(wrapper.findAll('[data-testid^="vehicle-log-download"]')).toHaveLength(1)
  })

  it('reads the list once while telemetry keeps coming', async () => {
    await mountPage(VehicleLogsPage)
    expect(api.vehicleLogs).toHaveBeenCalledOnce()
    for (const heartbeat_age_ms of [10, 20, 30]) {
      setVehicle({ heartbeat_age_ms })
      await flushPromises()
    }
    expect(api.vehicleLogs).toHaveBeenCalledOnce()
  })

  it('opens what is already here and downloads the rest', async () => {
    const { wrapper, router, get } = await mountPage(VehicleLogsPage)
    expect(get('vehicle-log-6').text()).toContain('No date')
    expect(wrapper.find('[data-testid="vehicle-log-open-6"]').exists()).toBe(false)
    await get('vehicle-log-open-5').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('log')
    expect(useLogViewStore().origin).toBe('vehicle')
  })

  it('shows the progress of a download and stops it', async () => {
    let finish: (result: unknown) => void = () => {}
    api.vehicleLogDownload.mockReturnValue(new Promise((resolve) => (finish = resolve)))
    const { wrapper, get } = await mountPage(VehicleLogsPage)
    await get('vehicle-log-download-6').trigger('click')
    // The speed is not known yet.
    expect(get('vehicle-log-6').text()).toContain('Working out the time left')
    setVehicle({ log_transfer: { log_id: 6, done: 500, total: 2000, bytes_per_s: 100 } })
    await flushPromises()
    expect(get('vehicle-log-6').get('[role="progressbar"]').attributes('aria-valuenow')).toBe('25')
    expect(get('vehicle-log-6').text()).toContain('0:15')
    await get('vehicle-log-cancel-6').trigger('click')
    expect(api.vehicleLogsCancel).toHaveBeenCalledWith(1)
    finish({ outcome: 'failed', error: { kind: 'cancelled' } })
    await flushPromises()
    expect(wrapper.find('[data-testid="vehicle-log-download-6"]').exists()).toBe(true)
  })

  it('says why there is no list', async () => {
    api.vehicleLogs.mockResolvedValue({ outcome: 'failed', error: { kind: 'unreadable' } })
    const { get } = await mountPage(VehicleLogsPage)
    expect(get('logs-list-error').text()).toContain("couldn't read this log")
  })

  it('tells no vehicle and a silent one apart', async () => {
    const none = await mountPage(VehicleLogsPage, null)
    expect(none.wrapper.text()).toContain('Connect to a vehicle')
    const silent = await mountPage(VehicleLogsPage, { stale: true })
    expect(silent.wrapper.text()).toContain('stopped answering')
    expect(silent.get('logs-refresh').attributes('disabled')).toBeDefined()
    expect(api.vehicleLogs).not.toHaveBeenCalled()
  })
})

describe('Saved logs', () => {
  it('opens a saved log', async () => {
    const { wrapper, router } = await mountPage(SavedLogsPage)
    await wrapper.get('button[aria-label="Open sys1-log5.bin"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('log')
    expect(useLogViewStore().origin).toBe('saved')
  })

  it('does not call back someone who left while the log was opening', async () => {
    let opened: (result: unknown) => void = () => {}
    api.logOpenSaved.mockReturnValue(new Promise((resolve) => (opened = resolve)))
    const { wrapper, router } = await mountPage(SavedLogsPage)
    await wrapper.get('button[aria-label="Open sys1-log5.bin"]').trigger('click')
    const view = useLogViewStore()
    await router.push('/other')
    const pushed = vi.spyOn(router, 'push')
    wrapper.unmount()
    opened({ outcome: 'opened', log_id: 4, summary: logSummary() })
    await flushPromises()
    expect(pushed).not.toHaveBeenCalled()
    expect(view.log).toBeNull()
    expect(api.logClose).toHaveBeenCalledOnce()
  })

  it('stays here when nothing was picked', async () => {
    api.logOpenFile.mockResolvedValue({ outcome: 'cancelled' })
    const { router, get } = await mountPage(SavedLogsPage)
    await get('logs-open-file').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/')
  })

  it('tells an empty folder from one that cannot be read', async () => {
    api.savedLogs.mockResolvedValue([])
    expect((await mountPage(SavedLogsPage)).wrapper.text()).toContain('No logs yet')
    api.savedLogs.mockRejectedValue('no permission')
    expect((await mountPage(SavedLogsPage)).wrapper.text()).toContain('no permission')
  })
})
