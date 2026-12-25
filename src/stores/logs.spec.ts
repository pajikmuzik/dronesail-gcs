import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { flushPromises } from '@vue/test-utils'
import { vehicle } from '@/test/gcsFixtures'
import type { ListedLog, LogDownloadResult, SavedLog } from '@/services/logsApi'

const api = vi.hoisted(() => ({
  vehicleLogs: vi.fn(),
  vehicleLogDownload: vi.fn(),
  vehicleLogsCancel: vi.fn(async () => undefined),
  savedLogs: vi.fn(async (): Promise<unknown[]> => []),
}))
vi.mock('@/services/logsApi', () => api)

const { useLogsStore } = await import('./logs')
const { useGcsStore } = await import('./gcs')
const { useToastStore } = await import('@/ui/toasts')

const listed = (id: number, size_bytes = 1000): ListedLog => ({
  log: { id, time_utc_s: null, size_bytes },
  file_name: `log${id}.bin`,
})
function use(systemId: number) {
  const gcs = useGcsStore()
  gcs.snapshot = { ...gcs.snapshot, vehicles: [vehicle({ system_id: systemId })] }
}
/** Downloads that wait until the test answers them. */
function heldDownloads() {
  const answers: ((r: LogDownloadResult) => void)[] = []
  api.vehicleLogDownload.mockImplementation(() => new Promise((resolve) => answers.push(resolve)))
  return answers
}
const DONE: LogDownloadResult = { outcome: 'done', file_name: 'log.bin', bytes: 1000, shorter: false }

describe('logs store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.resetAllMocks()
    api.savedLogs.mockResolvedValue([])
    use(1)
  })

  it('keeps the list of each vehicle apart', async () => {
    const logs = useLogsStore()
    api.vehicleLogs.mockResolvedValueOnce({ outcome: 'done', logs: [listed(5)] })
    await logs.refreshVehicle()
    use(2)
    expect(logs.vehicleList).toBeNull()
    api.vehicleLogs.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'armed' } })
    await logs.refreshVehicle()
    expect(logs.listError).toBeTruthy()
    use(1)
    expect([logs.listError, logs.vehicleList?.length]).toEqual([null, 1])
  })

  it('keeps the old list when reading again fails', async () => {
    const logs = useLogsStore()
    api.vehicleLogs.mockResolvedValueOnce({ outcome: 'done', logs: [listed(5)] })
    await logs.refreshVehicle()
    api.vehicleLogs.mockRejectedValueOnce('gone')
    await logs.refreshVehicle()
    expect([logs.vehicleList?.length, logs.listing]).toEqual([1, false])
    expect(logs.listError).toBeTruthy()
  })

  it('downloads one log after the other', async () => {
    const logs = useLogsStore()
    const answers = heldDownloads()
    void logs.download(listed(1))
    void logs.download(listed(2))
    void logs.download(listed(2))
    expect([logs.downloadState(1), logs.downloadState(2), logs.queue.length]).toEqual([
      'running',
      'waiting',
      2,
    ])
    // The list would only be refused while a log is coming.
    await logs.refreshVehicle()
    expect(api.vehicleLogs).not.toHaveBeenCalled()
    answers[0]!(DONE)
    await flushPromises()
    expect(logs.downloadState(2)).toBe('running')
    expect(api.savedLogs).toHaveBeenCalledOnce()
    answers[1]!(DONE)
    await flushPromises()
    expect(logs.queue).toHaveLength(0)
  })

  it('goes on after a cancelled or empty log, and stops when the vehicle is lost', async () => {
    const logs = useLogsStore()
    const answers = heldDownloads()
    for (const id of [1, 2, 3, 4]) void logs.download(listed(id))
    await logs.cancel(1)
    expect(api.vehicleLogsCancel).toHaveBeenCalledWith(1)
    answers[0]!({ outcome: 'failed', error: { kind: 'cancelled' } })
    await flushPromises()
    expect(useToastStore().items).toHaveLength(0)
    answers[1]!({ outcome: 'failed', error: { kind: 'empty' } })
    await flushPromises()
    expect(logs.downloadState(3)).toBe('running')
    answers[2]!({ outcome: 'failed', error: { kind: 'link_lost' } })
    await flushPromises()
    expect(logs.queue).toHaveLength(0)
    expect(api.vehicleLogDownload).toHaveBeenCalledTimes(3)
  })

  it('drops a waiting log without telling the vehicle', async () => {
    const logs = useLogsStore()
    heldDownloads()
    void logs.download(listed(1))
    void logs.download(listed(2))
    await logs.cancel(2)
    expect(logs.downloadState(2)).toBeNull()
    expect(api.vehicleLogsCancel).not.toHaveBeenCalled()
  })

  it('takes a file for the download only when it is complete', async () => {
    const logs = useLogsStore()
    const file = { file_name: 'log5.bin', size_bytes: 1000 } as SavedLog
    api.savedLogs.mockResolvedValue([file])
    await logs.refreshSaved()
    expect(logs.savedCopy(listed(5))).toEqual(file)
    expect(logs.savedCopy(listed(5, 2000))).toBeNull()
  })
})
