import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { shallowRef } from 'vue'
import type { Map as MapLibreMap } from 'maplibre-gl'
import { MAP_KEY } from '@/app/mapContext'
import type { ActionRequest, ActionResult, VehicleInfo } from '@/services/gcsApi'
import { vehicle, showFirstActive } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import LiveMapMenu from './LiveMapMenu.vue'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
}))
vi.mock('maplibre-gl', () => ({
  Marker: class {
    setLngLat = () => this
    addTo = () => this
    remove = () => this
  },
}))

describe('LiveMapMenu', () => {
  beforeEach(() => void vehicleAction.mockReset().mockResolvedValue({ outcome: 'accepted' }))

  it('sends the vehicle it was opened for, and closes when another becomes active', async () => {
    const handlers = new Map<string, (event: unknown) => void>()
    const map = {
      on: (name: string, handler: (event: unknown) => void) => handlers.set(name, handler),
      off: () => {},
      getContainer: () => document.body,
    } as unknown as MapLibreMap
    const wrapper = mountWithApp(LiveMapMenu, {
      global: { provide: { [MAP_KEY as symbol]: shallowRef(map) } },
    })
    const show = async (...vehicles: VehicleInfo[]) => {
      showFirstActive(vehicles)
      await flushPromises()
    }
    const openMenu = async () => {
      const at = { lngLat: { lat: 47.2, lng: 8.6 }, point: { x: 10, y: 10 }, target: map }
      handlers.get('contextmenu')!({ ...at, preventDefault: () => {} })
      await flushPromises()
    }
    const one = vehicle({ system_id: 2, armed: true })

    await show(one)
    await openMenu()
    // A new snapshot of the same vehicle leaves it open.
    await show({ ...one })
    expect(wrapper.find('[data-testid="map-menu"]').exists()).toBe(true)
    await show(vehicle({ system_id: 1, armed: true }), one)
    expect(wrapper.find('[data-testid="map-menu"]').exists()).toBe(false)

    await openMenu()
    await wrapper.get('[data-testid="fly-here"]').trigger('click')
    expect(vehicleAction).toHaveBeenCalledOnce()
    expect(vehicleAction.mock.calls[0]?.[0].system_id).toBe(1)
  })
})
