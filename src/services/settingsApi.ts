import { commands, type AppError, type Settings_Serialize } from '@/bindings'
import { isTauri } from './tauri'

export type Settings = Settings_Serialize

/** Defaults used outside Tauri; they mirror `gcs_types::Settings::default()`,
 * except that a browser preview, or an app that can't read its settings, needs no safety notice and no guide. */
export const DEFAULT_SETTINGS: Settings = {
  schema_version: 1,
  theme: 'system',
  units: 'metric',
  gcs_system_id: 255,
  saved_links: [],
  last_link_type: null,
  tlog_enabled: true,
  tlog_dir: null,
  sitl_ardupilot_dir: null,
  map_layer: 'osm',
  map_custom_source: null,
  map_areas_url: null,
  tile_cache_mb: 1024,
  takeoff_alt_m: 10,
  live_layouts: {},
  favourite_params: [],
  update_check_at_start: true,
  safety_notice_accepted: true,
  first_run_guide_done: true,
  setup_confirmations: {},
}

export async function loadSettings(): Promise<Settings> {
  if (!isTauri()) return { ...DEFAULT_SETTINGS }
  return commands.getSettings()
}

export async function saveSettings(settings: Settings): Promise<Settings> {
  if (!isTauri()) return { ...settings }
  return commands.setSettings(settings)
}

/** Turns whatever a command rejected with into a readable message. */
export function errorMessage(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'message' in error) {
    return String((error as AppError).message)
  }
  return String(error)
}
