import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { mapArea, offlineMaps } from '@/test/mapFixtures'

const api = vi.hoisted(() => ({
  mapAreaCancel: vi.fn(),
  mapAreaDismiss: vi.fn(),
  mapAreaDelete: vi.fn(async () => null),
}))
vi.mock('@/services/offlineMapsApi', () => api)
const push = vi.hoisted(() => vi.fn())
vi.mock('vue-router', () => ({ useRouter: () => ({ push }) }))

const { useOfflineMapsStore } = await import('@/stores/offlineMaps')
const { useSettingsStore } = await import('@/stores/settings')
const { default: OfflineAreas } = await import('./OfflineAreas.vue')

async function mountCard(maps = offlineMaps()) {
  const wrapper = mountWithApp(OfflineAreas, { attachTo: document.body })
  const offline = useOfflineMapsStore()
  offline.maps = maps
  await flushPromises()
  return { wrapper, offline, status: () => wrapper.get('[data-testid="offline-status"]').text() }
}

describe('OfflineAreas', () => {
  beforeEach(() => vi.clearAllMocks())

  it('lists the areas and deletes one only after a question', async () => {
    const { wrapper } = await mountCard(offlineMaps({ areas: [mapArea()] }))
    const row = wrapper.get('[data-testid="offline-area-a1"]')
    expect(row.text()).toContain('Canberra')
    expect(row.text()).toContain('20.0 × 20.0 km')
    expect(row.text()).toContain('15 MB')
    await row.get('button').trigger('click')
    await flushPromises()
    expect(api.mapAreaDelete).not.toHaveBeenCalled()
    const dialog = new DOMWrapper(document.body)
    const confirm = dialog.findAll('button').find((b) => b.text() === 'Delete area')!
    await confirm.trigger('click')
    await flushPromises()
    expect(api.mapAreaDelete).toHaveBeenCalledWith('a1')
    wrapper.unmount()
  })

  it('shows a download, which can be cancelled, and starts no second one', async () => {
    const { wrapper, offline, status } = await mountCard(
      offlineMaps({ download: { state: 'running', name: 'Canberra', done_bytes: 5e6, total_bytes: 20e6 } }),
    )
    expect(offline.pageOpen).toBe(true)
    expect(status()).toContain('Downloading Canberra')
    expect(wrapper.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('25')
    expect(wrapper.get('[data-testid="offline-add"]').attributes('disabled')).toBeDefined()
    await wrapper.get('[data-testid="offline-cancel"]').trigger('click')
    expect(api.mapAreaCancel).toHaveBeenCalled()
    wrapper.unmount()
    expect(offline.pageOpen).toBe(false)
  })

  it('says why a download failed until that is dismissed', async () => {
    const { wrapper, status } = await mountCard(
      offlineMaps({
        download: { state: 'failed', name: 'Canberra', error: { kind: 'network', message: 'timed out' } },
      }),
    )
    expect(status()).toContain("Canberra wasn't downloaded")
    expect(status()).toContain('timed out')
    await wrapper.get('[data-testid="offline-dismiss"]').trigger('click')
    expect(api.mapAreaDismiss).toHaveBeenCalled()
    wrapper.unmount()
  })

  it('saves another address, and an empty one as the default', async () => {
    const { wrapper } = await mountCard()
    const settings = useSettingsStore()
    const update = vi.spyOn(settings, 'update').mockResolvedValue(undefined as never)
    const input = wrapper.get('[data-testid="offline-source"] input, input[data-testid="offline-source"]')
    const save = () => wrapper.findAll('button').find((b) => b.text() === 'Save')!
    expect(save().attributes('disabled')).toBeDefined()
    await input.setValue('ftp://maps')
    expect(wrapper.text()).toContain('starts with https://.')
    expect(save().attributes('disabled')).toBeDefined()
    await input.setValue(' https://example.org/world.pmtiles ')
    await save().trigger('click')
    expect(update).toHaveBeenCalledWith({ map_areas_url: 'https://example.org/world.pmtiles' })
    settings.settings = { ...settings.settings, map_areas_url: 'https://example.org/world.pmtiles' }
    await flushPromises()
    await input.setValue('')
    await save().trigger('click')
    expect(update).toHaveBeenLastCalledWith({ map_areas_url: null })
    wrapper.unmount()
  })
})
