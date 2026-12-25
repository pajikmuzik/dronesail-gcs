import { defineStore } from 'pinia'
import { computed, ref, watchEffect } from 'vue'
import {
  DEFAULT_SETTINGS,
  errorMessage,
  loadSettings,
  saveSettings,
  type Settings,
} from '@/services/settingsApi'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

type EffectiveTheme = 'light' | 'dark'

/**
 * User preferences, persisted by the Rust core in the app config directory.
 * Also owns the theme: it writes `data-theme` on <html>, which switches every
 * design token.
 */
export const useSettingsStore = defineStore('settings', () => {
  const settings = ref<Settings>({ ...DEFAULT_SETTINGS })
  const loaded = ref(false)
  const systemPrefersDark = ref(false)

  const effectiveTheme = computed<EffectiveTheme>(() => {
    if (settings.value.theme === 'system') return systemPrefersDark.value ? 'dark' : 'light'
    return settings.value.theme
  })

  function watchSystemTheme() {
    const query = window.matchMedia('(prefers-color-scheme: dark)')
    systemPrefersDark.value = query.matches
    query.addEventListener('change', (event) => (systemPrefersDark.value = event.matches))
  }

  watchEffect(() => {
    document.documentElement.dataset.theme = effectiveTheme.value
  })

  async function load() {
    watchSystemTheme()
    try {
      settings.value = await loadSettings()
    } catch (error) {
      useToastStore().push({
        tone: 'bad',
        title: i18n.global.t('settings.loadFailed'),
        description: errorMessage(error),
      })
    } finally {
      loaded.value = true
    }
  }

  /** Applies a change immediately and persists it; reverts if saving fails. */
  async function update(patch: Partial<Settings>): Promise<boolean> {
    const previous = settings.value
    settings.value = { ...previous, ...patch }
    try {
      settings.value = await saveSettings(settings.value)
      return true
    } catch (error) {
      settings.value = previous
      useToastStore().push({
        tone: 'bad',
        title: i18n.global.t('settings.saveFailed'),
        description: errorMessage(error),
      })
      return false
    }
  }

  return { settings, loaded, effectiveTheme, load, update }
})
