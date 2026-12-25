import type { RouteLocationRaw } from 'vue-router'

/** The Settings page a log is opened from; the log view returns there. */
export const logsRoute = (tab: 'vehicle' | 'saved') =>
  ({ name: 'settings', params: { category: 'logs', tab } }) satisfies RouteLocationRaw
