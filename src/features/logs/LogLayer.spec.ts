import { afterEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { shallowRef } from 'vue'
import type { LogTrackPoint } from '@/services/logsApi'
import { MAP_KEY } from '@/app/mapContext'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'
import { FakeMap, FakeMarker } from '@/test/fakeMap'

vi.mock('maplibre-gl', () => ({ Marker: FakeMarker }))
const api = vi.hoisted(() => ({ logOpenSaved: vi.fn(), logClose: vi.fn(async () => undefined) }))
vi.mock('@/services/logsApi', () => api)

const { useLogViewStore } = await import('@/stores/logView')
const { default: LogLayer } = await import('./LogLayer.vue')

const point = (time_s: number, yaw_deg: number | null = 90): LogTrackPoint => ({
  time_s,
  lat_deg: 49 + time_s / 1000,
  lon_deg: 16,
  alt_rel_m: 10,
  yaw_deg,
})

async function mountLayer(track: LogTrackPoint[], ready: FakeMap | null = new FakeMap()) {
  const given = shallowRef(ready)
  const wrapper = mountWithApp(LogLayer, {
    global: { provide: { [MAP_KEY as symbol]: given }, stubs: { teleport: true } },
  })
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 1, summary: logSummary({ track }) })
  await view.openSaved({ file_name: 'flight.bin' } as never, 'saved')
  await flushPromises()
  const map = ready ?? new FakeMap()
  const marker = () => map.container.querySelector<HTMLElement>('[data-testid="log-marker"]')
  return { wrapper, view, map, given, marker }
}

enableAutoUnmount(afterEach)

describe('LogLayer', () => {
  it('shows the flight and leaves the map as it was', async () => {
    const { wrapper, map, marker } = await mountLayer([point(0), point(1), point(2)])
    const before = { center: { lng: 1, lat: 2 }, zoom: 3, bearing: 4, pitch: 5 }
    expect([map.sources.size, map.layers.size, map.fitted]).toEqual([1, 1, 1])
    expect(marker()?.dataset.rotation).toBe('90')
    wrapper.unmount()
    expect([map.sources.size, map.layers.size]).toEqual([0, 0])
    expect(marker()).toBeNull()
    expect(map.camera).toEqual(before)
  })

  it('waits for the map, and draws nothing once the log was left', async () => {
    const map = new FakeMap()
    const { wrapper, given } = await mountLayer([point(0), point(1)], null)
    given.value = map
    await flushPromises()
    expect(map.layers.size).toBe(1)
    wrapper.unmount()

    const late = await mountLayer([point(0), point(1)], null)
    late.wrapper.unmount()
    late.given.value = map
    await flushPromises()
    expect(map.sources.size).toBe(0)
  })

  it('claims neither a heading nor a position the log does not have', async () => {
    const { view, marker } = await mountLayer([point(0), point(1), point(2, null)])
    expect([marker()?.dataset.shape, marker()?.style.opacity]).toEqual(['arrow', '1'])
    view.seek(2)
    await flushPromises()
    expect(marker()?.dataset.shape).toBe('dot')
    view.seek(50)
    await flushPromises()
    expect(marker()?.style.opacity).toBe('0.45')
  })
})
