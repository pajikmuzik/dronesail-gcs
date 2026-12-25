import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { defineComponent, h } from 'vue'
import { RouterView } from 'vue-router'
import { createAppRouter } from './router'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'
import { useLogViewStore } from '@/stores/logView'
import { useUiStore } from '@/stores/ui'

// jsdom has no WebGL: replace MapLibre with a counting stub.
const mapConstructed = vi.fn()
vi.mock('maplibre-gl', () => {
  class FakeMap {
    constructor() {
      mapConstructed()
    }
    resize() {}
    remove() {}
    isStyleLoaded() {
      return false
    }
    getSource() {
      return undefined
    }
    getLayer() {
      return undefined
    }
    getContainer() {
      return document.createElement('div')
    }
    getCenter() {
      return { lng: 0, lat: 0 }
    }
    getZoom() {
      return 1
    }
    getBearing() {
      return 0
    }
    getPitch() {
      return 0
    }
    jumpTo() {}
    getCanvas() {
      return document.createElement('canvas')
    }
    setPaintProperty() {}
    addControl() {}
    on() {}
    once() {}
    off() {}
  }
  class FakeControl {}
  return { Map: FakeMap, AttributionControl: FakeControl, Marker: class {}, setWorkerUrl: () => {} }
})

// No canvas either.
vi.mock('uplot', () => ({
  default: class {
    static join = () => [[]]
    setData() {}
    setScale() {}
    setSize() {}
    destroy() {}
  },
}))
vi.mock('@/services/logsApi', () => ({
  logOpenSaved: async () => ({ outcome: 'opened', log_id: 1, summary: logSummary() }),
  logSeries: async () => [],
  logClose: async () => undefined,
}))

async function mountApp(path = '/live') {
  const router = createAppRouter()
  await router.push(path)
  await router.isReady()
  const Root = defineComponent(() => () => h(RouterView))
  const wrapper = mountWithApp(Root, { global: { plugins: [router] }, attachTo: document.body })
  await flushPromises()
  return { router, wrapper }
}

function press(key: string, init: KeyboardEventInit = {}) {
  window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, ...init }))
}

describe('ShellLayout', () => {
  beforeEach(() => mapConstructed.mockClear())

  it('keeps the size of the map under Settings', async () => {
    const { router, wrapper } = await mountApp('/live')
    const columns = () => wrapper.get('main').element.parentElement!.style.gridTemplateColumns
    const live = columns()
    expect(live).toContain('--panel-left')
    await router.push('/settings/connection')
    await flushPromises()
    expect(columns()).toBe(live)
    expect(wrapper.findAll('aside')).toHaveLength(2)
    // From a place without a left panel too.
    await router.push('/map-area')
    await flushPromises()
    const area = columns()
    expect(area).not.toBe(live)
    await router.push('/settings/connection')
    await flushPromises()
    expect(columns()).toBe(area)
    wrapper.unmount()
  })

  it('creates the map exactly once across Live, Plan and Settings', async () => {
    const { router, wrapper } = await mountApp('/live')
    expect(wrapper.find('[data-testid="map-controls"]').exists()).toBe(true)
    await router.push('/plan')
    await router.push('/settings/preferences')
    await router.push('/map-area')
    await flushPromises()
    expect(wrapper.find('[data-testid="area-panel"]').exists()).toBe(true)
    await router.push('/live')
    await flushPromises()
    expect(mapConstructed).toHaveBeenCalledTimes(1)
    wrapper.unmount()
  })

  it('switches views with the L, P and "," shortcuts and returns from Settings with Esc', async () => {
    const { router, wrapper } = await mountApp('/live')

    press('p')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('plan')

    press(',')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('settings')

    press('Escape')
    await flushPromises()
    // Settings returns to the view it was opened from.
    expect(router.currentRoute.value.name).toBe('plan')

    press('l')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('live')
    wrapper.unmount()
  })

  it('returns from the area screen to the map preferences with Esc', async () => {
    const { router, wrapper } = await mountApp('/map-area')
    press('Escape')
    await flushPromises()
    expect(router.currentRoute.value.params).toMatchObject({ category: 'preferences', tab: 'map' })
    wrapper.unmount()
  })

  it('ignores shortcuts while typing in a field', async () => {
    const { router, wrapper } = await mountApp('/live')
    const input = document.createElement('input')
    document.body.appendChild(input)
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'p', bubbles: true }))
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('live')
    input.remove()
    wrapper.unmount()
  })

  it('ignores shortcuts behind a dialog', async () => {
    const { router, wrapper } = await mountApp('/live')
    useUiStore().guideOpen = true
    await flushPromises()
    press('p')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('live')
    wrapper.unmount()
  })

  it('leaves the keys to an open list', async () => {
    const { router, wrapper } = await mountApp('/settings/preferences')
    const list = document.createElement('div')
    list.setAttribute('role', 'listbox')
    const option = list.appendChild(document.createElement('div'))
    document.body.appendChild(list)
    for (const key of ['Escape', 'p']) {
      option.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
      await flushPromises()
      expect(router.currentRoute.value.name).toBe('settings')
    }
    list.remove()
    wrapper.unmount()
  })

  it('hides the dock in Settings and shows it in Live', async () => {
    const { router, wrapper } = await mountApp('/live')
    expect(wrapper.find('nav[aria-label="Main navigation"]').exists()).toBe(true)
    await router.push('/settings/preferences')
    await flushPromises()
    expect(wrapper.find('nav[aria-label="Main navigation"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('toggles between Live and Plan with the single dock button', async () => {
    const { router, wrapper } = await mountApp('/live')
    const toggle = () => wrapper.get('[data-testid="dock-view-toggle"]')

    expect(toggle().attributes('aria-label')).toBe('Switch to Plan')
    await toggle().trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('plan')

    expect(toggle().attributes('aria-label')).toBe('Switch to Live')
    await toggle().trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('live')
    wrapper.unmount()
  })

  it('centres the dock on the page, not inside the map cell', async () => {
    // Regression: inside <main> the dock moved when Plan dropped the right panel.
    const { router, wrapper } = await mountApp('/live')
    for (const path of ['/live', '/plan']) {
      await router.push(path)
      await flushPromises()
      const layer = wrapper.get('[data-testid="dock-layer"]')
      expect(layer.element.closest('main')).toBeNull()
      expect(layer.classes()).toEqual(expect.arrayContaining(['absolute', 'inset-x-0', 'justify-center']))
    }
    wrapper.unmount()
  })

  it('gives the lowest card of every side panel room for the dock', async () => {
    const { router, wrapper } = await mountApp('/live')
    for (const path of ['/live', '/plan', '/map-area']) {
      await router.push(path)
      await flushPromises()
      for (const panel of wrapper.findAll('aside')) {
        const cards = [panel.element.firstElementChild!, ...panel.element.firstElementChild!.children]
        const kept = cards.filter((card) => /(^|:)above-dock$/m.test([...card.classList].join('\n')))
        expect(kept, path).toHaveLength(1)
      }
    }
    wrapper.unmount()
  })

  it('shows unknown telemetry as "—" in the Live view', async () => {
    const { wrapper } = await mountApp('/live')
    const tiles = wrapper.findAll('[data-tile]')
    expect(tiles.length).toBe(12)
    // Without a vehicle every tile is unknown, never 0.
    expect(wrapper.findAll('[data-tile][data-empty]').length).toBe(12)
    expect(wrapper.find('[data-testid="vehicle-pill"]').text()).toContain('No vehicle')
    wrapper.unmount()
  })

  it('shows an opened log beside the same map and closes it with Esc', async () => {
    const { router, wrapper } = await mountApp('/live')
    const view = useLogViewStore()

    // Without a log there is nothing to show.
    await router.push('/log')
    expect(router.currentRoute.value.name).toBe('settings')

    await view.openSaved({ file_name: 'flight.bin' } as never, 'vehicle')
    await router.push('/log')
    await flushPromises()
    expect(router.currentRoute.value.name).toBe('log')
    expect(wrapper.text()).toContain('flight.bin')
    expect(wrapper.find('[data-testid="log-timeline"]').exists()).toBe(true)
    expect(wrapper.find('nav[aria-label="Main navigation"]').exists()).toBe(true)

    press('Escape')
    await flushPromises()
    // Back to the page it was opened from.
    expect(router.currentRoute.value.fullPath).toBe('/settings/logs/vehicle')
    expect(view.log).toBeNull()
    expect(mapConstructed).toHaveBeenCalledTimes(1)
    wrapper.unmount()
  })
})
