import type { Component } from 'vue'
import {
  Cable,
  Cpu,
  Gauge,
  ListChecks,
  ScrollText,
  HardDriveDownload,
  Cog,
  Rocket,
  Wrench,
} from '@lucide/vue'

export interface SettingsTab {
  id: string
  /** i18n key prefix: `<key>.title`, `<key>.description`. */
  key: string
  /** Milestone that fills this tab (see docs/ROADMAP.md), e.g. "4.R2". */
  milestone: string
}

export interface SettingsCategory {
  id: string
  key: string
  icon: Component
  /** Milestone that fills this page (see docs/ROADMAP.md), e.g. "5". */
  milestone: string
  /** A tabbed category shows its tabs as a bar on the page; each tab is a route (ADR 0008). */
  tabs?: readonly SettingsTab[]
}

/**
 * Settings categories (ADR 0008). Flight Controller and Sensors follow the
 * reference configurator's tabs; Logs and Firmware live here rather than in
 * the dock. Tools holds the MAVLink inspector (M4.R4d) and the
 * file browser (M5.1).
 */
export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = [
  { id: 'connection', key: 'settings.categories.connection', icon: Cable, milestone: '1' },
  {
    id: 'first-setup',
    key: 'settings.categories.firstSetup',
    icon: Rocket,
    milestone: '7.2',
    tabs: [
      { id: 'overview', key: 'settings.tabs.firstSetup.overview', milestone: '7.2' },
      { id: 'frame', key: 'settings.tabs.firstSetup.frame', milestone: '7.2' },
      { id: 'accel', key: 'settings.tabs.firstSetup.accel', milestone: '7.2' },
      { id: 'receiver', key: 'settings.tabs.firstSetup.receiver', milestone: '7.2' },
      { id: 'modes', key: 'settings.tabs.firstSetup.modes', milestone: '7.2' },
      { id: 'motors', key: 'settings.tabs.firstSetup.motors', milestone: '7.2' },
      { id: 'battery', key: 'settings.tabs.firstSetup.battery', milestone: '7.2' },
      { id: 'failsafes', key: 'settings.tabs.firstSetup.failsafes', milestone: '7.2' },
      { id: 'compass', key: 'settings.tabs.firstSetup.compass', milestone: '7.2' },
      { id: 'ready', key: 'settings.tabs.firstSetup.ready', milestone: '7.2' },
      { id: 'quicktune', key: 'settings.tabs.firstSetup.quicktune', milestone: '7.2' },
    ],
  },
  { id: 'parameters', key: 'settings.categories.parameters', icon: ListChecks, milestone: '4.1' },
  {
    id: 'flight-controller',
    key: 'settings.categories.flightController',
    icon: Cpu,
    milestone: '4.R2',
    tabs: [
      { id: 'frame', key: 'settings.tabs.frame', milestone: '4.R2' },
      { id: 'motors', key: 'settings.tabs.motors', milestone: '4.R4' },
      { id: 'rc-input', key: 'settings.tabs.rcInput', milestone: '4.R3' },
      { id: 'ports', key: 'settings.tabs.ports', milestone: '4.R2' },
      { id: 'pid-tuning', key: 'settings.tabs.pidTuning', milestone: '4.R6' },
      { id: 'osd', key: 'settings.tabs.osd', milestone: '4.R7' },
      { id: 'ekf', key: 'settings.tabs.ekf', milestone: '4.R2' },
      { id: 'other', key: 'settings.tabs.other', milestone: '4.R2' },
    ],
  },
  {
    id: 'sensors',
    key: 'settings.categories.sensors',
    icon: Gauge,
    milestone: '4.R1',
    tabs: [
      { id: 'health', key: 'settings.tabs.health', milestone: '4.3' },
      { id: 'imu', key: 'settings.tabs.imu', milestone: '4.R1' },
      { id: 'compass', key: 'settings.tabs.compass', milestone: '4.R1' },
      { id: 'gps', key: 'settings.tabs.gps', milestone: '4.R1' },
      { id: 'vision', key: 'settings.tabs.vision', milestone: '4.R5' },
      { id: 'optical-flow', key: 'settings.tabs.opticalFlow', milestone: '4.R5' },
      { id: 'rangefinder', key: 'settings.tabs.rangefinder', milestone: '4.R5' },
      { id: 'hw-id', key: 'settings.tabs.hwId', milestone: '4.R1' },
    ],
  },
  {
    id: 'logs',
    key: 'settings.categories.logs',
    icon: ScrollText,
    milestone: '5',
    tabs: [
      { id: 'vehicle', key: 'settings.tabs.vehicleLogs', milestone: '5' },
      { id: 'saved', key: 'settings.tabs.savedLogs', milestone: '5' },
    ],
  },
  { id: 'firmware', key: 'settings.categories.firmware', icon: HardDriveDownload, milestone: '6' },
  {
    id: 'tools',
    key: 'settings.categories.tools',
    icon: Wrench,
    milestone: '4.R4d',
    tabs: [
      { id: 'mavlink-inspector', key: 'settings.tabs.mavlinkInspector', milestone: '4.R4d' },
      { id: 'files', key: 'settings.tabs.files', milestone: '5.1' },
    ],
  },
  {
    id: 'preferences',
    key: 'settings.categories.preferences',
    icon: Cog,
    milestone: '0',
    tabs: [
      { id: 'general', key: 'settings.tabs.general', milestone: '0' },
      { id: 'map', key: 'settings.tabs.map', milestone: '7' },
      { id: 'about', key: 'settings.tabs.about', milestone: '8' },
    ],
  },
]

export const DEFAULT_CATEGORY = 'connection'

export function findCategory(id: string | undefined): SettingsCategory | undefined {
  return SETTINGS_CATEGORIES.find((c) => c.id === id)
}

/**
 * Where a pre-ADR-0008 URL (`setup/<section>`, `tuning`, `geofence`) leads
 * now, so saved links keep their destination. `undefined` for anything else.
 */
const LEGACY_SETUP: Record<string, [category: string, tab: string]> = {
  prearm: ['sensors', 'health'],
  sensors: ['sensors', 'health'],
  calibration: ['sensors', 'imu'],
  frame: ['flight-controller', 'frame'],
  radio: ['flight-controller', 'rc-input'],
  'flight-modes': ['flight-controller', 'rc-input'],
  failsafe: ['flight-controller', 'other'],
  power: ['flight-controller', 'other'],
  outputs: ['flight-controller', 'motors'],
}
export function legacyRoute(
  category: string,
  tab: string | undefined,
): { category: string; tab?: string } | undefined {
  if (category === 'setup') {
    const [cat, t] = LEGACY_SETUP[tab ?? ''] ?? ['sensors', 'health']
    return { category: cat, tab: t }
  }
  if (category === 'tuning') return { category: 'flight-controller', tab: 'pid-tuning' }
  // Fences are edited in the Plan view; their parameters are on the Parameters page.
  if (category === 'geofence') return { category: 'parameters' }
  return undefined
}

/** The tab a URL names, or `undefined` when the category has no such tab. */
export function findTab(
  category: SettingsCategory | undefined,
  id: string | undefined,
): SettingsTab | undefined {
  return category?.tabs?.find((t) => t.id === id)
}
