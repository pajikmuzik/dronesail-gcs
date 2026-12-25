import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { mount } from '@vue/test-utils'
import { i18n } from '@/i18n'
import { emptySnapshot } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'

const nav = vi.hoisted(() => ({ push: vi.fn(), mode: 'live' }))
vi.mock('vue-router', () => ({
  useRouter: () => ({ push: nav.push }),
  useRoute: () => ({ meta: { mode: nav.mode } }),
}))
let send: (snapshot: ReturnType<typeof emptySnapshot>) => void = () => {}
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  subscribeGcs: async (on: typeof send) => void (send = on),
}))

const { useGcsStore } = await import('@/stores/gcs')
const { useSettingsStore } = await import('@/stores/settings')
const { useUiStore } = await import('@/stores/ui')
const { default: FirstRunGuide } = await import('./FirstRunGuide.vue')

const body = () => new DOMWrapper(document.body)
const at = (id: string) => body().find(`[data-testid="${id}"]`)
const click = async (id: string) => {
  await at(id).trigger('click')
  await flushPromises()
}

async function mountGuide({ done = false, armed = false } = {}) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const settings = useSettingsStore()
  settings.settings = { ...settings.settings, first_run_guide_done: done }
  settings.loaded = true
  const gcs = useGcsStore()
  await gcs.start()
  const say = async (isArmed: boolean, stale = false) => {
    send({ ...emptySnapshot(), links: [link()], vehicles: [vehicle({ armed: isArmed, stale })] })
    await flushPromises()
  }
  if (armed) await say(true)
  wrapper = mount(FirstRunGuide, { global: { plugins: [pinia, i18n] }, attachTo: document.body })
  await flushPromises()
  return { settings, ui: useUiStore(), say }
}
let wrapper: ReturnType<typeof mount> | undefined

describe('FirstRunGuide', () => {
  beforeEach(() => {
    nav.push.mockClear()
    nav.mode = 'live'
  })
  afterEach(() => wrapper?.unmount())

  it('opens by itself once, over Live only', async () => {
    const first = await mountGuide()
    expect(at('guide-connect').exists()).toBe(true)
    await click('guide-skip')
    expect(at('guide-connect').exists()).toBe(false)
    expect(first.settings.settings.first_run_guide_done).toBe(true)
    wrapper!.unmount()
    await mountGuide({ done: true })
    expect(at('guide-connect').exists()).toBe(false)
    wrapper!.unmount()
    nav.mode = 'settings'
    await mountGuide()
    expect(at('guide-connect').exists()).toBe(false)
  })

  it('goes through the steps, and starts at the first when it is opened again', async () => {
    const { settings, ui } = await mountGuide()
    await click('guide-next')
    expect(at('guide-row-gps').text()).toContain('—')
    await click('guide-next')
    expect(at('guide-places').text()).toContain('E-stop')
    expect(at('guide-skip').exists()).toBe(false)
    await click('guide-back')
    expect(at('guide-check').exists()).toBe(true)
    await click('guide-next')
    await click('guide-next')
    expect(ui.guideOpen).toBe(false)
    expect(settings.settings.first_run_guide_done).toBe(true)
    ui.guideOpen = true
    await flushPromises()
    expect(at('guide-connect').exists()).toBe(true)
  })

  it('never covers the emergency stop of an armed vehicle', async () => {
    const { settings, ui, say } = await mountGuide()
    await say(false)
    expect(at('guide-connect').text()).toContain('The vehicle is connected.')
    await say(false, true)
    expect(at('guide-connect').text()).not.toContain('The vehicle is connected.')
    await say(true)
    expect(at('guide-connect').exists()).toBe(false)
    expect(ui.guideOpen).toBe(false)
    // The user did not close it: next time it opens again.
    expect(settings.settings.first_run_guide_done).toBe(false)
    ui.guideOpen = true
    await flushPromises()
    expect(at('guide-connect').exists()).toBe(false)
    wrapper!.unmount()
    await mountGuide({ armed: true })
    expect(at('guide-connect').exists()).toBe(false)
  })

  it('stays open when a message above it is dismissed', async () => {
    const { ui } = await mountGuide()
    const toasts = document.createElement('div')
    toasts.dataset.toasts = ''
    const elsewhere = document.createElement('div')
    document.body.append(toasts, elsewhere)
    const press = async (on: HTMLElement) => {
      // Reka listens only after the task in which the dialog opened.
      await new Promise((done) => setTimeout(done))
      on.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0 }))
      await flushPromises()
    }
    await press(toasts)
    expect(ui.guideOpen).toBe(true)
    await press(elsewhere)
    expect(ui.guideOpen).toBe(false)
    toasts.remove()
    elsewhere.remove()
  })

  it('shows only the fields for the chosen connection', async () => {
    await mountGuide()
    const inert = (type: string) => at(`fields-${type}`).attributes('inert') !== undefined
    expect([inert('serial'), inert('sitl')]).toEqual([false, true])
    const simulator = body()
      .findAll('button')
      .find((b) => b.text() === 'Simulator')!
    await simulator.trigger('click')
    await flushPromises()
    expect([inert('serial'), inert('sitl')]).toEqual([true, false])
    expect(at('guide-hint').text()).toContain('does not come with this app')
  })

  it.each([
    ['guide-health', 'sensors', 'health'],
    ['guide-setup', 'first-setup', 'overview'],
  ])('leads to a settings page (%s)', async (button, category, tab) => {
    const { ui } = await mountGuide()
    await click('guide-next')
    await click(button)
    expect(ui.guideOpen).toBe(false)
    expect(nav.push).toHaveBeenCalledWith({ name: 'settings', params: { category, tab } })
  })
})
