import { afterEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h } from 'vue'
import { i18n } from '@/i18n'
import { emptySnapshot } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'

vi.mock('vue-router', () => ({
  useRouter: () => ({ push: vi.fn() }),
  useRoute: () => ({ meta: { mode: 'live' } }),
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
const { default: SafetyNotice } = await import('./SafetyNotice.vue')

const at = (id: string) => new DOMWrapper(document.body).find(`[data-testid="${id}"]`)
const press = async (id: string) => {
  await at(id).trigger('click')
  await flushPromises()
}
const close = () => new DOMWrapper(document.body).find('[aria-label="Close"]')

let wrapper: ReturnType<typeof mount> | undefined
async function start({ accepted = false, guideDone = false, armed = false } = {}) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const settings = useSettingsStore()
  settings.settings = {
    ...settings.settings,
    safety_notice_accepted: accepted,
    first_run_guide_done: guideDone,
  }
  settings.loaded = true
  await useGcsStore().start()
  const say = async (isArmed: boolean) => {
    send({ ...emptySnapshot(), links: [link()], vehicles: [vehicle({ armed: isArmed })] })
    await flushPromises()
  }
  if (armed) await say(true)
  const Both = defineComponent(() => () => [h(SafetyNotice), h(FirstRunGuide)])
  wrapper = mount(Both, { global: { plugins: [pinia, i18n] }, attachTo: document.body })
  await flushPromises()
  return { settings, ui: useUiStore(), say }
}

describe('SafetyNotice', () => {
  afterEach(() => wrapper?.unmount())

  it('comes before the guide and closes only with "I understand"', async () => {
    const { settings } = await start()
    expect(at('safety-notice').text()).toContain('The pilot is always responsible')
    expect(at('guide-connect').exists()).toBe(false)
    expect(close().exists()).toBe(false)

    document.activeElement!.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
    )
    // Reka listens for a press outside only after the task in which the dialog opened.
    await new Promise((done) => setTimeout(done))
    document.body.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0 }))
    await flushPromises()
    expect(at('safety-notice').exists()).toBe(true)
    expect(settings.settings.safety_notice_accepted).toBe(false)

    await press('safety-understand')
    expect(at('safety-notice').exists()).toBe(false)
    expect(settings.settings.safety_notice_accepted).toBe(true)
    expect(at('guide-connect').exists()).toBe(true)
  })

  it('is not shown again, but can be read again and then closes like any dialog', async () => {
    const { ui } = await start({ accepted: true, guideDone: true })
    expect(at('safety-notice').exists()).toBe(false)
    ui.safetyOpen = true
    await flushPromises()
    expect(at('safety-understand').text()).toBe('Close')
    await close().trigger('click')
    await flushPromises()
    expect(ui.safetyOpen).toBe(false)
    expect(at('guide-connect').exists()).toBe(false)
  })

  it('shows somebody who has seen the guide only the notice', async () => {
    await start({ guideDone: true })
    await press('safety-understand')
    expect(at('guide-connect').exists()).toBe(false)
  })

  it('never covers the emergency stop of an armed vehicle', async () => {
    const { settings, ui, say } = await start()
    await say(true)
    expect(at('safety-notice').exists()).toBe(false)
    expect(at('guide-connect').exists()).toBe(false)
    // Not accepted: it opens again at the next start, not right after the landing.
    expect(settings.settings.safety_notice_accepted).toBe(false)
    await say(false)
    expect(at('safety-notice').exists()).toBe(false)
    wrapper!.unmount()
    await start({ armed: true })
    expect(at('safety-notice').exists()).toBe(false)
    ui.safetyOpen = true
    await flushPromises()
    expect(at('safety-notice').exists()).toBe(false)
  })
})
