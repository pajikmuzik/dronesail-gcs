import { afterEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { ref } from 'vue'
import { MAP_KEY } from '@/app/mapContext'
import { mountWithApp } from '@/test/utils'
import { telemetry, vehicle } from '@/test/gcsFixtures'
import { FakeMap, FakeMarker } from '@/test/fakeMap'
import { useGcsStore } from '@/stores/gcs'

vi.mock('maplibre-gl', () => ({ Marker: FakeMarker }))
const { default: VehicleLayer } = await import('./VehicleLayer.vue')

enableAutoUnmount(afterEach)

describe('VehicleLayer', () => {
  it('leaves the map to an open log and keeps Follow for later', async () => {
    const map = new FakeMap()
    const wrapper = mountWithApp(VehicleLayer, {
      props: { hidden: false },
      global: { provide: { [MAP_KEY as symbol]: ref(map) }, stubs: { teleport: true } },
    })
    const gcs = useGcsStore()
    const fly = async (lat_deg: number) => {
      const position = { ...telemetry().position, lat_deg, lon_deg: 16 }
      gcs.snapshot = {
        ...gcs.snapshot,
        vehicles: [vehicle({ telemetry: telemetry({ position: position as never }) })],
      }
      await flushPromises()
    }
    await fly(49)
    await fly(49)
    const follow = () => wrapper.find('[data-testid="follow-button"]')
    await follow().trigger('click')
    expect(follow().attributes('aria-pressed')).toBe('true')
    expect(map.container.classList.contains('vehicle-hidden')).toBe(false)

    await wrapper.setProps({ hidden: true })
    expect(map.container.classList.contains('vehicle-hidden')).toBe(true)
    expect(map.layers.get('vehicle-track')?.visibility).toBe('none')
    expect(follow().exists()).toBe(false)
    const eased = vi.spyOn(map, 'easeTo')
    await fly(49.001)
    expect(eased).not.toHaveBeenCalled()
    // Moving the map of the log is not looking away from the vehicle.
    map.emit('dragstart')

    await wrapper.setProps({ hidden: false })
    expect(map.layers.get('vehicle-track')?.visibility).toBe('visible')
    expect(follow().attributes('aria-pressed')).toBe('true')
    await fly(49.02)
    expect(eased).toHaveBeenCalledOnce()
  })

  it('leaves the map alone for a parked vehicle and under Settings', async () => {
    const map = new FakeMap()
    const wrapper = mountWithApp(VehicleLayer, {
      props: { covered: false },
      global: { provide: { [MAP_KEY as symbol]: ref(map) }, stubs: { teleport: true } },
    })
    const gcs = useGcsStore()
    const fly = async (lat_deg: number) => {
      const position = { ...telemetry().position, lat_deg, lon_deg: 16 }
      gcs.snapshot = {
        ...gcs.snapshot,
        vehicles: [vehicle({ telemetry: telemetry({ position: position as never }) })],
      }
      await flushPromises()
    }
    const points = () =>
      (map.getSource('vehicle-track') as { data: { geometry: { coordinates: unknown[] } } }).data.geometry
        .coordinates.length
    await fly(49)
    await wrapper.find('[data-testid="follow-button"]').trigger('click')
    map.camera = { center: { lng: 16, lat: 49 } }
    const eased = vi.spyOn(map, 'easeTo')
    await fly(49.000001) // GPS noise
    expect(eased).not.toHaveBeenCalled()

    await wrapper.setProps({ covered: true })
    await fly(49.02)
    await fly(49.04)
    expect(eased).not.toHaveBeenCalled()
    expect(points()).toBe(1)
    await wrapper.setProps({ covered: false })
    expect(eased).toHaveBeenCalledOnce()
    expect(points()).toBe(3)
  })
})
