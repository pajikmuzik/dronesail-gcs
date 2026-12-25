import type { VehicleTelemetry } from '@/services/gcsApi'
import { distanceM, type useUnits } from '@/composables/useUnits'
import type { Family } from './liveLayout'
import { batteryStatus, gpsStatus, staleAfter, vibrationStatus, type TileStatus } from './tileStatus'

/** What one tile shows. `value: null` renders "—". */
export interface TileModel {
  id: string
  label: string
  value: string | null
  unit?: string
  /** Second line; `''` keeps the line empty so tiles stay one height. */
  sub: string
  status?: TileStatus
  ageMs: number | null
  staleAfterMs: number
}

export interface TileContext {
  tm: VehicleTelemetry | null
  t: (key: string, values?: Record<string, unknown>) => string
  units: ReturnType<typeof useUnits>
  lowBandwidth: boolean
}

interface TileDef {
  id: string
  /** i18n key of the label (also used in the tile picker). */
  labelKey: string
  /** i18n key of a one-line explanation for the tile picker. */
  hintKey: string
  /** Requested period of the topic it shows, for the stale threshold. */
  periodMs: number
  build: (c: TileContext) => Omit<TileModel, 'id' | 'label' | 'staleAfterMs'>
}

const fixed = (v: number | null | undefined, digits = 0) =>
  v === null || v === undefined || !Number.isFinite(v) ? null : v.toFixed(digits)
const shown = (f: { text: string; value: number | null }) => (f.value === null ? null : f.text)

/** Every tile the right panel can show. */
export const TILES: readonly TileDef[] = [
  {
    id: 'altitude',
    labelKey: 'live.tiles.altitude',
    hintKey: 'live.tileHints.altitude',
    periodMs: 200,
    build: ({ tm, t, units }) => {
      const pos = tm?.position
      const alt = units.altitude(pos?.alt_rel_m)
      return {
        value: shown(alt),
        unit: alt.unit,
        sub: pos ? t('live.tiles.altMsl', { alt: units.altitude(pos.alt_msl_m).text, unit: alt.unit }) : '',
        ageMs: pos?.age_ms ?? null,
      }
    },
  },
  {
    id: 'alt_msl',
    labelKey: 'live.tiles.altitudeMsl',
    hintKey: 'live.tileHints.altitudeMsl',
    periodMs: 200,
    build: ({ tm, units }) => {
      const alt = units.altitude(tm?.position?.alt_msl_m)
      return { value: shown(alt), unit: alt.unit, sub: '', ageMs: tm?.position?.age_ms ?? null }
    },
  },
  {
    id: 'terrain',
    labelKey: 'live.tiles.terrain',
    hintKey: 'live.tileHints.terrain',
    periodMs: 1000,
    build: ({ tm, t, units }) => {
      const terrain = tm?.terrain
      const agl = units.altitude(terrain?.height_above_terrain_m)
      return {
        value: shown(agl),
        unit: agl.unit,
        sub: terrain
          ? t('live.tiles.terrainSub', {
              alt: units.altitude(terrain.terrain_alt_msl_m).text,
              unit: agl.unit,
            })
          : '',
        ageMs: terrain?.age_ms ?? null,
      }
    },
  },
  {
    id: 'groundspeed',
    labelKey: 'live.tiles.groundSpeed',
    hintKey: 'live.tileHints.groundSpeed',
    periodMs: 200,
    build: ({ tm, units }) => {
      const gs = units.speed(tm?.vfr?.groundspeed_mps)
      return { value: shown(gs), unit: gs.unit, sub: '', ageMs: tm?.vfr?.age_ms ?? null }
    },
  },
  {
    id: 'airspeed',
    labelKey: 'live.tiles.airspeed',
    hintKey: 'live.tileHints.airspeed',
    periodMs: 200,
    build: ({ tm, t, units }) => {
      const vfr = tm?.vfr
      const as = units.speed(vfr?.airspeed_mps)
      const gs = units.speed(vfr?.groundspeed_mps)
      return {
        value: shown(as),
        unit: as.unit,
        sub: vfr ? t('live.tiles.gsSub', { speed: gs.text, unit: gs.unit }) : '',
        ageMs: vfr?.age_ms ?? null,
      }
    },
  },
  {
    id: 'climb',
    labelKey: 'live.tiles.climb',
    hintKey: 'live.tileHints.climb',
    periodMs: 200,
    build: ({ tm, units }) => {
      const climb = units.climb(tm?.vfr?.climb_mps)
      return { value: shown(climb), unit: climb.unit, sub: '', ageMs: tm?.vfr?.age_ms ?? null }
    },
  },
  {
    id: 'heading',
    labelKey: 'live.tiles.heading',
    hintKey: 'live.tileHints.heading',
    periodMs: 200,
    build: ({ tm }) => ({
      value: fixed(tm?.vfr?.heading_deg),
      unit: '°',
      sub: '',
      ageMs: tm?.vfr?.age_ms ?? null,
    }),
  },
  {
    id: 'gps',
    labelKey: 'live.tiles.gps',
    hintKey: 'live.tileHints.gps',
    periodMs: 500,
    build: ({ tm, t }) => {
      const gps = tm?.gps
      return {
        value: gps ? t(`live.gpsFix.${gps.fix}`) : null,
        sub: gps
          ? t('live.tiles.gpsSub', { sats: gps.satellites ?? '—', hdop: fixed(gps.hdop, 1) ?? '—' })
          : '',
        status: gpsStatus(gps ?? null),
        ageMs: gps?.age_ms ?? null,
      }
    },
  },
  {
    id: 'satellites',
    labelKey: 'live.tiles.satellites',
    hintKey: 'live.tileHints.satellites',
    periodMs: 500,
    build: ({ tm, t }) => {
      const gps = tm?.gps
      return {
        value: gps?.satellites === null || gps?.satellites === undefined ? null : String(gps.satellites),
        sub: gps ? t('live.tiles.hdopSub', { hdop: fixed(gps.hdop, 1) ?? '—' }) : '',
        ageMs: gps?.age_ms ?? null,
      }
    },
  },
  {
    id: 'gps_accuracy',
    labelKey: 'live.tiles.gpsAccuracy',
    hintKey: 'live.tileHints.gpsAccuracy',
    periodMs: 500,
    build: ({ tm, t, units }) => {
      const gps = tm?.gps
      const h = units.altitude(gps?.h_acc_m, 1)
      const v = units.altitude(gps?.v_acc_m, 1)
      return {
        value: shown(h),
        unit: h.unit,
        sub: gps ? t('live.tiles.vertAccSub', { acc: v.text, unit: v.unit }) : '',
        ageMs: gps?.age_ms ?? null,
      }
    },
  },
  {
    id: 'ekf',
    labelKey: 'live.tiles.ekf',
    hintKey: 'live.tileHints.ekf',
    periodMs: 500,
    build: ({ tm, t }) => {
      const ekf = tm?.ekf
      return {
        value: ekf ? t(`live.ekfState.${ekf.state}`) : null,
        sub: ekf?.flags.gps_glitching ? t('live.tiles.gpsGlitch') : '',
        status: ekf ? ekf.state : undefined,
        ageMs: ekf?.age_ms ?? null,
      }
    },
  },
  {
    id: 'battery',
    labelKey: 'live.tiles.battery',
    hintKey: 'live.tileHints.battery',
    periodMs: 1000,
    build: ({ tm, t }) => {
      const b = tm?.battery
      return {
        value: fixed(b?.voltage_v, 1),
        unit: t('units.v'),
        sub: b
          ? t('live.tiles.batterySub', {
              current: fixed(b.current_a, 1) ?? '—',
              remaining: b.remaining_pct ?? '—',
            })
          : '',
        status: batteryStatus(b ?? null),
        ageMs: b?.age_ms ?? null,
      }
    },
  },
  {
    id: 'battery_remaining',
    labelKey: 'live.tiles.batteryRemaining',
    hintKey: 'live.tileHints.batteryRemaining',
    periodMs: 1000,
    build: ({ tm, t }) => {
      const b = tm?.battery
      return {
        value: b?.remaining_pct === null || b?.remaining_pct === undefined ? null : String(b.remaining_pct),
        unit: '%',
        sub:
          b?.consumed_mah === null || b?.consumed_mah === undefined
            ? ''
            : t('live.tiles.consumedSub', { mah: b.consumed_mah }),
        status: batteryStatus(b ?? null),
        ageMs: b?.age_ms ?? null,
      }
    },
  },
  {
    id: 'current',
    labelKey: 'live.tiles.current',
    hintKey: 'live.tileHints.current',
    periodMs: 1000,
    build: ({ tm, t }) => ({
      value: fixed(tm?.battery?.current_a, 1),
      unit: t('units.a'),
      sub: '',
      ageMs: tm?.battery?.age_ms ?? null,
    }),
  },
  {
    id: 'rc',
    labelKey: 'live.tiles.rcSignal',
    hintKey: 'live.tileHints.rcSignal',
    periodMs: 500,
    build: ({ tm, t }) => {
      const rc = tm?.rc
      return {
        value: rc?.rssi_pct === null || rc?.rssi_pct === undefined ? null : String(rc.rssi_pct),
        unit: '%',
        sub: rc ? t('live.tiles.rcSub', { count: rc.channels_us.length }) : '',
        ageMs: rc?.age_ms ?? null,
      }
    },
  },
  {
    id: 'home',
    labelKey: 'live.tiles.home',
    hintKey: 'live.tileHints.home',
    periodMs: 200,
    build: ({ tm, units }) => {
      const pos = tm?.position
      const home = tm?.home
      const d =
        pos &&
        home &&
        pos.lat_deg !== null &&
        pos.lon_deg !== null &&
        home.lat_deg !== null &&
        home.lon_deg !== null
          ? units.distance(distanceM(pos.lat_deg, pos.lon_deg, home.lat_deg, home.lon_deg))
          : units.distance(null)
      return { value: shown(d), unit: d.unit, sub: '', ageMs: pos?.age_ms ?? null }
    },
  },
  {
    id: 'throttle',
    labelKey: 'live.tiles.throttle',
    hintKey: 'live.tileHints.throttle',
    periodMs: 200,
    build: ({ tm }) => ({
      value: tm?.vfr ? String(tm.vfr.throttle_pct) : null,
      unit: '%',
      sub: '',
      ageMs: tm?.vfr?.age_ms ?? null,
    }),
  },
  {
    id: 'wind',
    labelKey: 'live.tiles.wind',
    hintKey: 'live.tileHints.wind',
    periodMs: 1000,
    build: ({ tm, t, units }) => {
      const wind = tm?.wind
      const speed = units.speed(wind?.speed_mps)
      return {
        value: shown(speed),
        unit: speed.unit,
        sub: wind ? t('live.tiles.windFrom', { deg: fixed(wind.direction_deg) ?? '—' }) : '',
        ageMs: wind?.age_ms ?? null,
      }
    },
  },
  {
    id: 'vibration',
    labelKey: 'live.tiles.vibration',
    hintKey: 'live.tileHints.vibration',
    periodMs: 1000,
    build: ({ tm, t }) => {
      const vib = tm?.vibration
      return {
        value: vib ? fixed(Math.max(vib.x_mps2 ?? 0, vib.y_mps2 ?? 0, vib.z_mps2 ?? 0)) : null,
        unit: t('units.mps2'),
        sub: vib ? t('live.tiles.clipping', { count: vib.clipping.reduce((a, b) => a + b, 0) }) : '',
        status: vibrationStatus(vib ?? null),
        ageMs: vib?.age_ms ?? null,
      }
    },
  },
  {
    id: 'waypoint',
    labelKey: 'live.tiles.waypoint',
    hintKey: 'live.tileHints.waypoint',
    periodMs: 1000,
    build: ({ tm, t, units }) => {
      const mission = tm?.mission
      const dist = units.distance(tm?.nav?.wp_dist_m)
      return {
        value: mission ? (mission.total ? `${mission.seq}/${mission.total}` : String(mission.seq)) : null,
        sub: tm?.nav ? t('live.tiles.wpDist', { dist: dist.text, unit: dist.unit }) : '',
        ageMs: mission?.age_ms ?? null,
      }
    },
  },
  {
    id: 'wp_distance',
    labelKey: 'live.tiles.wpDistance',
    hintKey: 'live.tileHints.wpDistance',
    periodMs: 500,
    build: ({ tm, t, units }) => {
      const nav = tm?.nav
      const dist = units.distance(nav?.wp_dist_m)
      return {
        value: shown(dist),
        unit: dist.unit,
        sub: nav ? t('live.tiles.bearingSub', { deg: fixed(nav.target_bearing_deg) ?? '—' }) : '',
        ageMs: nav?.age_ms ?? null,
      }
    },
  },
  {
    id: 'xtrack',
    labelKey: 'live.tiles.crossTrack',
    hintKey: 'live.tileHints.crossTrack',
    periodMs: 500,
    build: ({ tm, units }) => {
      const x = units.altitude(tm?.nav?.xtrack_error_m, 1)
      return { value: shown(x), unit: x.unit, sub: '', ageMs: tm?.nav?.age_ms ?? null }
    },
  },
  {
    id: 'cpu_load',
    labelKey: 'live.tiles.cpuLoad',
    hintKey: 'live.tileHints.cpuLoad',
    periodMs: 1000,
    build: ({ tm, t }) => {
      const health = tm?.health
      return {
        value: fixed(health?.load_pct),
        unit: '%',
        sub:
          health && health.unhealthy.length > 0
            ? t('live.tiles.unhealthy', { list: health.unhealthy.join(', ') })
            : '',
        status: health ? (health.unhealthy.length > 0 ? 'warn' : 'ok') : undefined,
        ageMs: health?.age_ms ?? null,
      }
    },
  },
  {
    id: 'board_voltage',
    labelKey: 'live.tiles.boardVoltage',
    hintKey: 'live.tileHints.boardVoltage',
    periodMs: 1000,
    build: ({ tm, t }) => {
      const power = tm?.power
      return {
        value: fixed(power?.board_v, 2),
        unit: t('units.v'),
        sub: power?.servo_v ? t('live.tiles.servoSub', { volts: fixed(power.servo_v, 2) }) : '',
        ageMs: power?.age_ms ?? null,
      }
    },
  },
]

export const TILE_IDS: ReadonlySet<string> = new Set(TILES.map((d) => d.id))

/** Default tiles per family: what a pilot of that vehicle checks most. */
export const DEFAULT_TILES: Record<Family, readonly string[]> = {
  copter: [
    'altitude',
    'groundspeed',
    'climb',
    'gps',
    'ekf',
    'battery',
    'rc',
    'home',
    'throttle',
    'wind',
    'vibration',
    'waypoint',
  ],
  plane: [
    'altitude',
    'airspeed',
    'climb',
    'gps',
    'ekf',
    'battery',
    'rc',
    'home',
    'throttle',
    'wind',
    'waypoint',
    'xtrack',
  ],
  quad_plane: [
    'altitude',
    'airspeed',
    'climb',
    'gps',
    'ekf',
    'battery',
    'rc',
    'home',
    'throttle',
    'wind',
    'vibration',
    'waypoint',
  ],
  rover: [
    'groundspeed',
    'heading',
    'gps',
    'ekf',
    'battery',
    'rc',
    'home',
    'throttle',
    'waypoint',
    'wp_distance',
    'xtrack',
    'vibration',
  ],
}

/** The tiles to show, built from telemetry. Unknown ids are skipped. */
export function buildTiles(ids: readonly string[], c: TileContext): TileModel[] {
  return ids.flatMap((id) => {
    const def = TILES.find((d) => d.id === id)
    if (!def) return []
    return [
      {
        id,
        label: c.t(def.labelKey),
        staleAfterMs: staleAfter(def.periodMs, c.lowBandwidth),
        ...def.build(c),
      },
    ]
  })
}
