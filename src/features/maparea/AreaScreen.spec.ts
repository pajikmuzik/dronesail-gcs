import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { defineComponent, h, shallowRef } from 'vue'
import { MAP_KEY } from '@/app/mapContext'
import { mountWithApp } from '@/test/utils'
import { FakeMap } from '@/test/fakeMap'
import { mapArea, offlineMaps } from '@/test/mapFixtures'

const api = vi.hoisted(() => ({ mapAreaEstimate: vi.fn(), mapAreaDownload: vi.fn() }))
vi.mock('@/services/offlineMapsApi', () => api)
const push = vi.hoisted(() => vi.fn())
vi.mock('vue-router', () => ({ useRouter: () => ({ push }) }))

const { useOfflineMapsStore } = await import('@/stores/offlineMaps')
const { default: AreaLayer } = await import('./AreaLayer.vue')
const { default: AreaPanel } = await import('./AreaPanel.vue')

const estimate = (patch = {}) => ({
  outcome: 'done',
  estimate: { bytes: 15e6, free_bytes: 1e11, problem: null, ...patch },
})
const FRAME = { x: 100, y: 100, left: 100, top: 100, right: 130, bottom: 120, width: 30, height: 20 }

async function mountScreen() {
  const map = new FakeMap()
  const given = shallowRef<FakeMap | null>(map)
  const Both = defineComponent(() => () => [h(AreaLayer), h(AreaPanel)])
  const wrapper = mountWithApp(Both, { global: { provide: { [MAP_KEY as symbol]: given } } })
  await flushPromises()
  const rest = async () => {
    await vi.advanceTimersByTimeAsync(400)
    await flushPromises()
  }
  return { wrapper, map, rest, button: () => wrapper.get('[data-testid="area-download"]') }
}

enableAutoUnmount(afterEach)

describe('marking an area', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.resetAllMocks()
    api.mapAreaEstimate.mockResolvedValue(estimate())
    // Only the frame has a size; the map starts at the corner of the window.
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      return (this.dataset.testid === 'area-frame' ? FRAME : { left: 0, top: 0 }) as DOMRect
    })
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('downloads what is inside the frame', async () => {
    const { wrapper, rest, button } = await mountScreen()
    expect(wrapper.get('[data-testid="area-size"]').text()).toBe('Measuring…')
    expect(button().attributes('disabled')).toBeDefined()
    await rest()
    const bounds = {
      west_deg: expect.closeTo(17, 6),
      north_deg: expect.closeTo(49, 6),
      east_deg: expect.closeTo(17.3, 6),
      south_deg: expect.closeTo(48.8, 6),
    }
    expect(api.mapAreaEstimate).toHaveBeenCalledWith(bounds)
    expect(wrapper.get('[data-testid="area-size"]').text()).toBe('15 MB')
    api.mapAreaDownload.mockResolvedValue(null)
    await wrapper.get('[data-testid="area-name"] input, input[data-testid="area-name"]').setValue('  Field ')
    await button().trigger('click')
    await flushPromises()
    expect(api.mapAreaDownload).toHaveBeenCalledWith('Field', bounds)
    expect(push).toHaveBeenCalled()
  })

  it('asks for the size once the map rests, and ignores a late answer for an older frame', async () => {
    let late: (value: unknown) => void = () => {}
    api.mapAreaEstimate.mockImplementationOnce(() => new Promise((resolve) => (late = resolve)))
    const { wrapper, map, rest } = await mountScreen()
    await rest()
    for (const handler of map.handlers.get('moveend')!) handler()
    await flushPromises()
    late(estimate({ bytes: 99e6 }))
    await flushPromises()
    expect(wrapper.get('[data-testid="area-size"]').text()).toBe('Measuring…')
    await rest()
    expect(wrapper.get('[data-testid="area-size"]').text()).toBe('15 MB')
    expect(api.mapAreaEstimate).toHaveBeenCalledTimes(2)
  })

  it('says why an area cannot be downloaded', async () => {
    api.mapAreaEstimate.mockResolvedValue(
      estimate({ problem: { kind: 'not_enough_space', needed_bytes: 15e6, free_bytes: 1e6 } }),
    )
    const { wrapper, rest, button } = await mountScreen()
    await rest()
    expect(wrapper.get('[data-testid="area-problem"]').text()).toContain('Not enough free space')
    expect(button().attributes('disabled')).toBeDefined()
    useOfflineMapsStore().maps = offlineMaps({
      download: { state: 'running', name: 'Canberra', done_bytes: 0, total_bytes: null },
    })
    await flushPromises()
    expect(wrapper.get('[data-testid="area-problem"]').text()).toContain('Another area')
  })

  it('asks again by itself when the connection is back', async () => {
    api.mapAreaEstimate.mockResolvedValueOnce({
      outcome: 'failed',
      error: { kind: 'network', message: 'offline' },
    })
    const { wrapper, rest, button } = await mountScreen()
    await rest()
    expect(wrapper.get('[data-testid="area-problem"]').text()).toContain('internet connection')
    await vi.advanceTimersByTimeAsync(5000)
    await flushPromises()
    expect(button().attributes('disabled')).toBeUndefined()
    await vi.advanceTimersByTimeAsync(20000)
    expect(api.mapAreaEstimate).toHaveBeenCalledTimes(2)
  })

  it('needs a name', async () => {
    const { wrapper, rest, button } = await mountScreen()
    await rest()
    expect(button().attributes('disabled')).toBeUndefined()
    await wrapper.get('[data-testid="area-name"] input, input[data-testid="area-name"]').setValue(' ')
    expect(button().attributes('disabled')).toBeDefined()
    expect(wrapper.text()).toContain('Enter a name.')
  })

  it('keeps north up while open, outlines the areas, and leaves the map as it was', async () => {
    const { wrapper, map } = await mountScreen()
    const store = useOfflineMapsStore()
    expect(map.camera).toMatchObject({ bearing: 0, pitch: 0 })
    expect(map.turnable).toBe(false)
    store.maps = offlineMaps({ areas: [mapArea()] })
    await flushPromises()
    const outlines = map.getSource('area-outlines') as { data: GeoJSON.FeatureCollection }
    expect(outlines.data.features).toHaveLength(1)
    wrapper.unmount()
    expect(map.camera).toEqual({ center: { lng: 1, lat: 2 }, zoom: 3, bearing: 4, pitch: 5 })
    expect([map.turnable, map.layers.size, map.sources.size, store.frame]).toEqual([true, 0, 0, null])
    expect(map.handlers.get('moveend')).toEqual([])
  })
})
