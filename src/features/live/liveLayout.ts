import { computed } from 'vue'
import type { LiveLayout, VehicleClass } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'

/**
 * Vehicle families with their own Live layout. Each family has its own flight
 * modes and sensible tiles (airspeed on a plane, cross-track on a rover), so
 * the pilot customises each one separately.
 */
export type Family = 'copter' | 'plane' | 'quad_plane' | 'rover'

export function familyOf(vehicleClass: VehicleClass | null | undefined): Family {
  switch (vehicleClass) {
    case 'plane':
      return 'plane'
    case 'quad_plane':
      return 'quad_plane'
    case 'rover':
    case 'boat':
      return 'rover'
    default:
      return 'copter'
  }
}

/**
 * Version of the action ids written by this app. 1: Arm, the mode list and
 * the E-stop became grid items (before, they were fixed controls).
 */
export const ACTIONS_VERSION = 1

/** Keeps known ids only, in order, without duplicates. */
export function knownIds(ids: readonly string[], known: ReadonlySet<string>): string[] {
  return [...new Set(ids)].filter((id) => known.has(id))
}

const sameList = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((id, i) => id === b[i])

/**
 * The active vehicle's family and its saved layout. Without a vehicle the
 * copter layout is shown. A list equal to the default is stored as `null`, so
 * later changes to the defaults still reach the pilot.
 */
export function useLiveLayout() {
  const gcs = useGcsStore()
  const settings = useSettingsStore()

  const family = computed(() => familyOf(gcs.activeVehicle?.class))
  const layout = computed<LiveLayout>(
    () =>
      settings.settings.live_layouts[family.value] ?? {
        tiles: null,
        actions: null,
        actions_version: ACTIONS_VERSION,
      },
  )

  function save(part: 'tiles' | 'actions', ids: string[], defaults: readonly string[]) {
    const next: LiveLayout = {
      ...layout.value,
      [part]: sameList(ids, defaults) ? null : ids,
      ...(part === 'actions' ? { actions_version: ACTIONS_VERSION } : {}),
    }
    return settings.update({
      live_layouts: { ...settings.settings.live_layouts, [family.value]: next },
    })
  }

  return { family, layout, save }
}
