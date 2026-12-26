import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { nextTick } from 'vue'
import { mountWithApp } from '@/test/utils'
import { useSettingsStore } from '@/stores/settings'
import { useUpdatesStore } from '@/stores/updates'
import type { UpdateBlocker, UpdateStatus, UpdateWay } from '@/services/updatesApi'
import UpdateCard from './UpdateCard.vue'

const api = vi.hoisted(() => ({
  subscribeUpdates: vi.fn(),
  updateCheck: vi.fn(),
  updateDownload: vi.fn(),
  updateCancel: vi.fn(),
  updateInstall: vi.fn(),
  updateRestart: vi.fn(),
  openReleasePage: vi.fn(),
}))
vi.mock('@/services/updatesApi', () => api)
enableAutoUnmount(afterEach)

const version = '0.1.1'

describe('UpdateCard', () => {
  beforeEach(() => vi.clearAllMocks())

  async function card(status: UpdateStatus, blocker: UpdateBlocker | null = null, way: UpdateWay = 'in_app') {
    const wrapper = mountWithApp(UpdateCard, { attachTo: document.body })
    useUpdatesStore().state = { status, blocker, way }
    await nextTick()
    const step = wrapper.get<HTMLButtonElement>('[data-testid="update-step"]')
    return {
      wrapper,
      step,
      status: () => wrapper.get('[data-testid="update-status"]').text(),
      note: () => wrapper.get('[data-testid="update-note"]').text(),
    }
  }
  const dialogs = () => new DOMWrapper(document.body).findAll('[data-modal]')

  it('checks only when asked to', async () => {
    const { step, status } = await card({ state: 'idle' })
    expect(status()).toBe('Not checked since the app started.')
    expect(api.updateCheck).not.toHaveBeenCalled()
    await step.trigger('click')
    expect(api.updateCheck).toHaveBeenCalledOnce()
  })

  it('downloads after a press', async () => {
    const { step, status } = await card({ state: 'available', version })
    expect(status()).toBe('Version 0.1.1 is available.')
    expect(api.updateDownload).not.toHaveBeenCalled()
    await step.trigger('click')
    expect(api.updateDownload).toHaveBeenCalledOnce()
  })

  it('installs only after a second yes', async () => {
    const { step } = await card({ state: 'ready', version })
    await step.trigger('click')
    expect(api.updateInstall).not.toHaveBeenCalled()
    const confirm = dialogs()[0]!
      .findAll('button')
      .find((b) => b.text() === 'Install and restart')!
    await confirm.trigger('click')
    expect(api.updateInstall).toHaveBeenCalledOnce()
  })

  it('takes the question away when a vehicle is armed meanwhile', async () => {
    const { step } = await card({ state: 'ready', version })
    await step.trigger('click')
    expect(dialogs()).toHaveLength(1)
    useUpdatesStore().state = { status: { state: 'ready', version }, blocker: 'armed', way: 'in_app' }
    await flushPromises()
    expect(dialogs()).toHaveLength(0)
  })

  it.each<[UpdateStatus, UpdateBlocker]>([
    [{ state: 'available', version }, 'armed'],
    [{ state: 'ready', version }, 'motor_test'],
    [{ state: 'installed', version }, 'flashing'],
  ])('waits in %o', async (status, blocker) => {
    const { step, note } = await card(status, blocker)
    expect(step.element.disabled).toBe(true)
    expect(note()).toMatch(/^Not now: /)
  })

  it('leads to the page where the app cannot replace itself', async () => {
    const { step, note } = await card({ state: 'available', version }, null, 'page')
    expect(note()).toContain('install it as you did this one')
    await step.trigger('click')
    expect(api.openReleasePage).toHaveBeenCalledOnce()
    expect(api.updateDownload).not.toHaveBeenCalled()
  })

  it('shows how far the download is, and stops it', async () => {
    const { step, status } = await card({
      state: 'downloading',
      version,
      done_bytes: 5e7,
      total_bytes: 1e8,
    })
    expect(status()).toBe('Downloading version 0.1.1: 50 MB of 100 MB')
    expect(useUpdatesStore().percent).toBe(50)
    await step.trigger('click')
    expect(api.updateCancel).toHaveBeenCalledOnce()
  })

  it('lets nothing else be started while it installs', async () => {
    await card({ state: 'installing', version })
    expect(dialogs()).toHaveLength(1)
    expect(dialogs()[0]!.findAll('button')).toHaveLength(0)
  })

  it('says that a file with a wrong signature was not installed', async () => {
    const { status } = await card({ state: 'failed', error: { kind: 'signature' } })
    expect(status()).toContain('Nothing was installed.')
  })

  it('turns the check at the start off', async () => {
    const { wrapper } = await card({ state: 'idle' })
    expect(useSettingsStore().settings.update_check_at_start).toBe(true)
    await wrapper.get('[role="switch"]').trigger('click')
    expect(useSettingsStore().settings.update_check_at_start).toBe(false)
  })
})
