import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useSettingsStore } from '@/stores/settings'

/** A value ready to show: `text` is "—" when unknown. */
export interface Formatted {
  text: string
  unit: string
  /** The number in display units, or `null` when unknown. */
  value: number | null
}

const M_TO_FT = 3.28084
const MPS_TO_MPH = 2.23694
const M_PER_MILE = 1609.344
const UNKNOWN = '—'

type Num = number | null | undefined

function fmt(value: Num, scale: number, digits: number, unit: string): Formatted {
  if (value === null || value === undefined || !Number.isFinite(value))
    return { text: UNKNOWN, unit, value: null }
  const v = value * scale
  return { text: v.toFixed(digits), unit, value: v }
}

/**
 * Display conversion. Everything inside the app is SI; only what is shown
 * changes with the unit setting (metric: m, m/s; imperial: ft, mph).
 */
export function useUnits() {
  const settings = useSettingsStore()
  const { t } = useI18n()
  const imperial = computed(() => settings.settings.units === 'imperial')

  const altitude = (m: Num, digits = 1) =>
    imperial.value ? fmt(m, M_TO_FT, 0, t('units.ft')) : fmt(m, 1, digits, t('units.m'))
  /** Like `altitude`, but keeps its digits in feet too (a rangefinder's centimetres matter). */
  const distanceFine = (m: Num, digits: number) =>
    imperial.value ? fmt(m, M_TO_FT, digits, t('units.ft')) : fmt(m, 1, digits, t('units.m'))
  const speed = (mps: Num, digits = 1) =>
    imperial.value ? fmt(mps, MPS_TO_MPH, digits, t('units.mph')) : fmt(mps, 1, digits, t('units.mps'))
  const climb = (mps: Num) =>
    imperial.value ? fmt(mps, M_TO_FT, 1, t('units.ftps')) : fmt(mps, 1, 1, t('units.mps'))
  function distance(m: Num): Formatted {
    if (m === null || m === undefined || !Number.isFinite(m)) {
      return { text: UNKNOWN, unit: imperial.value ? t('units.ft') : t('units.m'), value: null }
    }
    if (imperial.value) {
      return m * M_TO_FT < 5280 ? fmt(m, M_TO_FT, 0, t('units.ft')) : fmt(m, 1 / M_PER_MILE, 2, t('units.mi'))
    }
    return m < 1000 ? fmt(m, 1, 0, t('units.m')) : fmt(m, 1 / 1000, 2, t('units.km'))
  }
  /** Converts a display-unit altitude back to metres (for inputs). */
  const altitudeToMetres = (v: number) => (imperial.value ? v / M_TO_FT : v)
  const altitudeFromMetres = (m: number) => (imperial.value ? m * M_TO_FT : m)
  const speedToMps = (v: number) => (imperial.value ? v / MPS_TO_MPH : v)
  const speedFromMps = (m: number) => (imperial.value ? m * MPS_TO_MPH : m)

  return {
    imperial,
    altitude,
    distanceFine,
    speed,
    climb,
    distance,
    altitudeToMetres,
    altitudeFromMetres,
    speedToMps,
    speedFromMps,
    altitudeUnit: computed(() => (imperial.value ? t('units.ft') : t('units.m'))),
    speedUnit: computed(() => (imperial.value ? t('units.mph') : t('units.mps'))),
  }
}

/** Great-circle distance in metres (haversine; plenty for map distances). */
export function distanceM(lat1: number, lon1: number, lat2: number, lon2: number): number {
  const r = 6_371_000
  const toRad = Math.PI / 180
  const dLat = (lat2 - lat1) * toRad
  const dLon = (lon2 - lon1) * toRad
  const a =
    Math.sin(dLat / 2) ** 2 + Math.cos(lat1 * toRad) * Math.cos(lat2 * toRad) * Math.sin(dLon / 2) ** 2
  return 2 * r * Math.asin(Math.min(1, Math.sqrt(a)))
}
