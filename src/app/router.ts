import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'
import ShellLayout from './ShellLayout.vue'
import LiveLeftPanel from '@/features/live/LiveLeftPanel.vue'
import LiveRightPanel from '@/features/live/LiveRightPanel.vue'
import LiveMapMenu from '@/features/live/LiveMapMenu.vue'
import PlanLeftPanel from '@/features/plan/PlanLeftPanel.vue'
import PlanRightPanel from '@/features/plan/PlanRightPanel.vue'
import LogLayer from '@/features/logs/LogLayer.vue'
import LogTimeline from '@/features/logs/LogTimeline.vue'
import LogView from '@/features/logs/LogView.vue'
import AreaLayer from '@/features/maparea/AreaLayer.vue'
import AreaPanel from '@/features/maparea/AreaPanel.vue'
import { logsRoute } from '@/features/logs/logRoute'
import SettingsLayout from '@/features/settings/SettingsLayout.vue'
import { DEFAULT_CATEGORY } from '@/features/settings/categories'
import { useLogViewStore } from '@/stores/logView'

declare module 'vue-router' {
  interface RouteMeta {
    /** Which top-level mode the route belongs to. */
    mode: 'live' | 'plan' | 'log' | 'area' | 'settings'
  }
}

/**
 * One ShellLayout hosts every route, so the single map instance in MapRegion
 * stays mounted while the modes swap the named views around it.
 */
export const routes: RouteRecordRaw[] = [
  {
    path: '/',
    component: ShellLayout,
    children: [
      { path: '', redirect: '/live' },
      {
        path: 'live',
        name: 'live',
        components: { left: LiveLeftPanel, right: LiveRightPanel, map: LiveMapMenu },
        meta: { mode: 'live' },
      },
      {
        path: 'plan',
        name: 'plan',
        components: { left: PlanLeftPanel, right: PlanRightPanel },
        meta: { mode: 'plan' },
      },
      {
        // Opened from Settings › Logs; there is nothing to show without a log
        // (after a reload, for example).
        path: 'log',
        name: 'log',
        components: { left: LogView, map: LogLayer, bottom: LogTimeline },
        meta: { mode: 'log' },
        beforeEnter: () => useLogViewStore().log !== null || logsRoute('saved'),
      },
      {
        // Opened from Preferences › Map: marks an area to download.
        path: 'map-area',
        name: 'map-area',
        components: { right: AreaPanel, map: AreaLayer },
        meta: { mode: 'area' },
      },
      { path: 'settings', redirect: `/settings/${DEFAULT_CATEGORY}` },
      {
        // A tabbed category keeps its tab in the URL (ADR 0008).
        path: 'settings/:category/:tab?',
        name: 'settings',
        components: { overlay: SettingsLayout },
        meta: { mode: 'settings' },
      },
    ],
  },
  { path: '/:pathMatch(.*)*', redirect: '/live' },
]

export function createAppRouter() {
  // Hash history: the packaged app is served from a custom protocol without
  // server-side fallback, so path-based history would break on reload.
  return createRouter({ history: createWebHashHistory(), routes })
}

export const router = createAppRouter()
