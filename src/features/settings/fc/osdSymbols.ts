import type { OsdSymbol } from './osdLayout'

/**
 * Our own line drawings of the OSD's symbol cells, in a cell of 12 × 18
 * (ADR 0014: ArduPilot's OSD fonts are not shipped, their licence is unclear).
 */
export const OSD_SYMBOL_PATHS: Record<OsdSymbol, string> = {
  arrow: 'M6 14V4M2.5 7.5 6 4l3.5 3.5',
  aspd: 'M2 6h8M2 9h5M2 12h8',
  batt: 'M3 5.5h6V15H3zM5 5.5V4h2v1.5M4.8 12.8h2.4M4.8 10.3h2.4',
  centre: 'M6 6v6M3 9h6',
  clock: 'M6 4.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9M6 6.5V9l1.8 1.2',
  eff: 'M7 4 3.5 9.5h5L5 15',
  fence: 'M2.5 14V7L4 5l1.5 2v7M6.5 14V7L8 5l1.5 2v7M1.5 10h9',
  gspd: 'M2 13a4.5 4.5 0 1 1 8 0M6 11l2-3',
  hdop: 'M6 4v3M6 11v3M1.5 9h3M7.5 9h3',
  home: 'M1.8 9 6 5l4.2 4M3.3 8.2V14h5.4V8.2',
  line: 'M1 9h10',
  link: 'M2 14v-2M4.7 14v-4M7.3 14V8M10 14V5',
  lock: 'M3 9h6v5H3zM4.2 9V7a1.8 1.8 0 0 1 3.6 0v2',
  pitch: 'M2 9h8M6 7V4M4.5 5.2 6 3.8l1.5 1.4M6 11v3M4.5 12.8 6 14.2l1.5-1.4',
  rngf: 'M3 4h6M6 6v6M4.2 10.4 6 12.2l1.8-1.8M2 14.5h8',
  roll: 'M2 11 10 7M3 5.5a5 5 0 0 1 6 0M3 12.5a5 5 0 0 0 6 0',
  rssi: 'M6 14V9M3.6 8.2a3 3 0 0 1 4.8 0M1.8 6a5.5 5.5 0 0 1 8.4 0',
  rung: 'M3 3v12M3 6h4M3 9h6M3 12h4',
  sat: 'M4.5 8 7.5 11M1.8 8.6 4 6.4l1.6 1.6-2.2 2.2zM6.5 13.3 8.7 11l1.6 1.6-2.2 2.2zM7 6.2A3.5 3.5 0 0 1 9 8.4',
  terrain: 'M1 14 4.5 8l2 3L8.5 7 11 14z',
  tick: 'M6 7v4',
  trip: 'M3 14c5 0 0-7 5-7M3 14h.1M8 7a1.6 1.6 0 1 0 0-3.2A1.6 1.6 0 0 0 8 7',
  up: 'M6 14V4M3.5 6.5 6 4l2.5 2.5M3.5 11.5 6 14l2.5-2.5',
  wind: 'M1.5 8h6a1.7 1.7 0 1 0-1.7-1.7M1.5 11h7.3a1.7 1.7 0 1 1-1.7 1.7',
  wp: 'M6 15 3 9.5a3.4 3.4 0 1 1 6 0zM6 8h.1',
  xtrack: 'M2 4v10M10 4v10M4 9h4M6.6 7.6 8 9l-1.4 1.4',
}
