import type { RouteLocationRaw } from 'vue-router'

/** The Settings page the area screen is opened from and returns to. */
export const mapPreferencesRoute = {
  name: 'settings',
  params: { category: 'preferences', tab: 'map' },
} satisfies RouteLocationRaw
