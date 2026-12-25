import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { OfflineMaps } from '@/services/offlineMapsApi'
import { offlineMaps } from '@/test/mapFixtures'

const api = vi.hoisted(() => ({
  mapAreaDownload: vi.fn(),
  mapAreaCancel: vi.fn(),
  mapAreaDismiss: vi.fn(),
  mapAreaDelete: vi.fn(),
  subscribeMaps: vi.fn(),
}))
vi.mock('@/services/offlineMapsApi', () => api)

const { useOfflineMapsStore } = await import('./offlineMaps')
const { useToastStore } = await import('@/ui/toasts')

const bounds = { west_deg: 1, south_deg: 2, east_deg: 3, north_deg: 4 }
const running = (done_bytes: number, total_bytes: number | null) =>
  offlineMaps({ download: { state: 'running', name: 'Canberra', done_bytes, total_bytes } })

describe('offline maps store', () => {
  let send: (maps: OfflineMaps) => void
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.resetAllMocks()
    api.subscribeMaps.mockImplementation(async (on: typeof send) => void (send = on))
  })
  const titles = () => useToastStore().items.map((x) => x.title)

  it('mirrors the core once, and knows the progress only with a total', async () => {
    const store = useOfflineMapsStore()
    await store.follow()
    await store.follow()
    expect(api.subscribeMaps).toHaveBeenCalledTimes(1)
    send(running(0, null))
    expect([store.downloading, store.percent]).toEqual([true, null])
    send(running(25, 100))
    expect(store.percent).toBe(25)
  })

  it('tells how a download ended, unless the page shows it', async () => {
    const store = useOfflineMapsStore()
    await store.follow()
    send(running(1, 2))
    send(offlineMaps({ download: { state: 'done', name: 'Canberra' } }))
    expect(titles()).toEqual(['Canberra is ready for offline use'])
    send(running(1, 2))
    send(offlineMaps({ download: { state: 'failed', name: 'Canberra', error: { kind: 'source_changed' } } }))
    expect(titles()).toEqual(['Canberra is ready for offline use', "Canberra wasn't downloaded"])
    store.pageOpen = true
    send(running(1, 2))
    send(offlineMaps({ download: { state: 'done', name: 'Canberra' } }))
    expect(titles()).toHaveLength(2)
  })

  it('says why a download did not start', async () => {
    const store = useOfflineMapsStore()
    api.mapAreaDownload.mockResolvedValueOnce(null)
    expect(await store.download('Canberra', bounds)).toBe(true)
    api.mapAreaDownload.mockResolvedValueOnce({ kind: 'busy' })
    expect(await store.download('Canberra', bounds)).toBe(false)
    api.mapAreaDownload.mockRejectedValueOnce(new Error('gone'))
    expect(await store.download('Canberra', bounds)).toBe(false)
    expect(useToastStore().items.map((x) => x.description)).toEqual([
      'Another area is being downloaded. Wait until it is done.',
      'gone',
    ])
  })
})
