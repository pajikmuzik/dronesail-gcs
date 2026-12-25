import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { useSettingsStore } from './settings'

describe('settings store', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('uses defaults outside Tauri (GCS sysid 255, metric, system theme)', async () => {
    const store = useSettingsStore()
    await store.load()
    expect(store.settings.gcs_system_id).toBe(255)
    expect(store.settings.units).toBe('metric')
    expect(store.settings.theme).toBe('system')
  })

  it('writes the effective theme to <html data-theme>', async () => {
    const store = useSettingsStore()
    await store.load()
    await store.update({ theme: 'dark' })
    await nextTick()
    expect(document.documentElement.dataset.theme).toBe('dark')
    await store.update({ theme: 'light' })
    await nextTick()
    expect(document.documentElement.dataset.theme).toBe('light')
  })

  it('follows the OS when the theme is "system"', async () => {
    const store = useSettingsStore()
    await store.load()
    await store.update({ theme: 'system' })
    await nextTick()
    // matchMedia is mocked to "not dark" in test/setup.ts.
    expect(document.documentElement.dataset.theme).toBe('light')
  })
})
