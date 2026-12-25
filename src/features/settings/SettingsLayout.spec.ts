import { describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createAppRouter } from '@/app/router'
import { emptySnapshot } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import SettingsLayout from './SettingsLayout.vue'

vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  flightModes: () => Promise.resolve([]),
}))
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: vi.fn(),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

async function mountAt(path: string) {
  const router = createAppRouter()
  await router.push(path)
  await router.isReady()
  const wrapper = mountWithApp(SettingsLayout, { global: { plugins: [router] } })
  await flushPromises()
  return { router, wrapper }
}

describe('SettingsLayout (ADR 0008)', () => {
  it('lists the new categories and no Setup, Tuning or Geofence', async () => {
    const { wrapper } = await mountAt('/settings/firmware')
    const ids = wrapper.findAll('[data-testid^="settings-nav-"]').map((a) => a.attributes('data-testid'))
    expect(ids).toEqual([
      'settings-nav-connection',
      'settings-nav-first-setup',
      'settings-nav-parameters',
      'settings-nav-flight-controller',
      'settings-nav-sensors',
      'settings-nav-logs',
      'settings-nav-firmware',
      'settings-nav-tools',
      'settings-nav-preferences',
    ])
  })

  it('lists the sub-pages of the open category in the sidebar and opens the first one', async () => {
    const { router, wrapper } = await mountAt('/settings/flight-controller')
    expect(router.currentRoute.value.params).toMatchObject({ category: 'flight-controller', tab: 'frame' })
    const subs = wrapper.findAll('[data-testid^="settings-nav-flight-controller-"]')
    expect(subs.map((a) => a.text())).toEqual([
      'Frame Type',
      'Motors',
      'RC Input',
      'Ports',
      'PID Tuning',
      'OSD',
      'EKF',
      'Other',
    ])
    // Only the open category shows its sub-pages; exactly one link is the current page.
    expect(wrapper.find('[data-testid^="settings-nav-sensors-"]').exists()).toBe(false)
    expect(wrapper.findAll('nav a[aria-current="page"]').map((a) => a.attributes('data-testid'))).toEqual([
      'settings-nav-flight-controller-frame',
    ])
    // The page shows only the sub-page: its title, no tab row.
    expect(wrapper.get('[data-testid="settings-flight-controller"] h1').text()).toBe('Frame Type')
    // Frame Type is built (M4.R2): it waits for a vehicle, not for a milestone.
    expect(wrapper.find('[data-testid="settings-tab-placeholder"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="params-ready-noVehicle"]').exists()).toBe(true)
  })

  it('switches the page content when a sub-page is clicked in the sidebar', async () => {
    const { router, wrapper } = await mountAt('/settings/flight-controller/frame')
    await wrapper.get('[data-testid="settings-nav-flight-controller-pid-tuning"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.params.tab).toBe('pid-tuning')
    expect(
      wrapper.get('[data-testid="settings-nav-flight-controller-pid-tuning"]').attributes('aria-current'),
    ).toBe('page')
    expect(wrapper.get('[data-testid="settings-flight-controller"] h1').text()).toBe('PID Tuning')
    expect(wrapper.find('[data-testid="settings-tab-placeholder"]').exists()).toBe(false)
  })

  it('opens every sub-page scrolled to the top', async () => {
    const { wrapper } = await mountAt('/settings/flight-controller/frame')
    const scroller = () =>
      wrapper.get('[data-testid="settings-flight-controller"]').element.closest('div.scroll-y')
    const before = scroller()
    before!.scrollTop = 300
    await wrapper.get('[data-testid="settings-nav-flight-controller-motors"]').trigger('click')
    await flushPromises()
    // A new scroll container, not the old one still scrolled down.
    expect(scroller()).not.toBe(before)
    expect(scroller()!.scrollTop).toBe(0)
  })

  it('says that the link is lost on the pages with live values', async () => {
    const setStale = async (stale: boolean) => {
      useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ stale })] }
      await flushPromises()
    }
    const live = await mountAt('/settings/flight-controller/rc-input')
    const lost = () => live.wrapper.find('[data-testid="link-lost"]')
    expect(lost().exists()).toBe(false)
    await setStale(false)
    expect(lost().exists()).toBe(false)
    await setStale(true)
    expect(lost().text()).toContain('Link lost')
    await setStale(false)
    expect(lost().exists()).toBe(false)

    const other = await mountAt('/settings/preferences/general')
    await setStale(true)
    expect(other.wrapper.find('[data-testid="link-lost"]').exists()).toBe(false)
  })

  it('falls back to the first tab for an unknown one and drops a tab on a single page', async () => {
    const first = await mountAt('/settings/sensors/nope')
    expect(first.router.currentRoute.value.params.tab).toBe('health')
    const second = await mountAt('/settings/firmware/extra')
    expect(second.router.currentRoute.value.params.tab ?? '').toBe('')
  })

  it.each([
    ['/settings/setup/radio', 'flight-controller', 'rc-input'],
    ['/settings/setup/prearm', 'sensors', 'health'],
    ['/settings/setup', 'sensors', 'health'],
    ['/settings/tuning', 'flight-controller', 'pid-tuning'],
    ['/settings/geofence', 'parameters', ''],
    ['/settings/nonsense', 'connection', ''],
    ['/settings/logs', 'logs', 'vehicle'],
  ])('sends the old URL %s to its new place', async (path, category, tab) => {
    const { router } = await mountAt(path)
    expect(router.currentRoute.value.params.category).toBe(category)
    expect(router.currentRoute.value.params.tab ?? '').toBe(tab)
  })

  it('shows the M4.3 pre-arm and sensor pages on Sensors › Health, under the sub-page title', async () => {
    const { wrapper } = await mountAt('/settings/sensors/health')
    expect(wrapper.find('[data-testid="prearm-page"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="sensors-page"]').exists()).toBe(true)
    // One page title (the sub-page); the moved pages step down to section headings.
    const page = wrapper.get('[data-testid="settings-sensors"]')
    expect(page.findAll('h1').map((h) => h.text())).toEqual(['Health'])
  })

  it('shows the RC Input page on Flight Controller › RC Input', async () => {
    const { wrapper } = await mountAt('/settings/flight-controller/rc-input')
    expect(wrapper.get('[data-testid="settings-flight-controller"] h1').text()).toBe('RC Input')
    expect(wrapper.find('[data-testid="settings-tab-placeholder"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="params-ready-noVehicle"]').exists()).toBe(true)
  })
})
