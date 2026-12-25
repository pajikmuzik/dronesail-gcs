import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { VehicleInfo } from '@/services/gcsApi'
import type { Settings } from '@/services/settingsApi'
import { useSettingsStore } from './settings'

type Confirmations = Settings['setup_confirmations'][string]

/**
 * What the pilot confirmed in the first-setup guide (ADR 0029), per flight
 * controller: kept in the settings by the board's unique ID, and only until
 * its restart or the app closes for a board that does not send one.
 */
export const useSetupConfirmationsStore = defineStore('setupConfirmations', () => {
  const settings = useSettingsStore()
  /** For boards without a unique ID: until the restart, after which it may be another board. */
  const session = ref<Record<string, Confirmations>>({})
  const sessionKey = (vehicle: VehicleInfo) => `${vehicle.system_id}/${vehicle.reboots}`

  function given(vehicle: VehicleInfo, id: string): Record<string, number> | null {
    const all = vehicle.unique_id
      ? settings.settings.setup_confirmations[vehicle.unique_id]
      : session.value[sessionKey(vehicle)]
    const values = all?.[id]?.values
    if (!values) return null
    // JSON has no NaN: a value that came back as null matches nothing.
    return Object.fromEntries(Object.entries(values).map(([name, v]) => [name, v ?? NaN]))
  }

  /** Remembers a confirmation with the values it stands on; `null` takes it back. */
  async function set(vehicle: VehicleInfo, id: string, values: Record<string, number> | null) {
    const change = (old: Confirmations | undefined): Confirmations => {
      const others = Object.entries(old ?? {}).filter(([key]) => key !== id)
      return Object.fromEntries(values ? [...others, [id, { values }]] : others)
    }
    if (!vehicle.unique_id) {
      const key = sessionKey(vehicle)
      session.value = { ...session.value, [key]: change(session.value[key]) }
      return
    }
    const all = settings.settings.setup_confirmations
    await settings.update({
      setup_confirmations: { ...all, [vehicle.unique_id]: change(all[vehicle.unique_id]) },
    })
  }

  return { given, set }
})
