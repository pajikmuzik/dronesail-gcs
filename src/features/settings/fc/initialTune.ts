import type { Param } from '@/services/paramsApi'
import { isChanged, sameValue } from '../parameters/paramView'
import { resolveParam } from '../shared/paramAliases'

/**
 * Starting values for an untuned multicopter, from its propeller and battery
 * (ADR 0013). The list and the rules are ArduPilot's "Setting the Aircraft Up
 * for Tuning"; the curves between its published points are those of Mission
 * Planner's Initial Parameters page (`ConfigInitialParams.cs`). The P, I and
 * D gains are never touched. Nothing is written here: the card shows every
 * value as old and new first.
 */

export type Chemistry = 'lipo' | 'lipo_hv' | 'li_ion'
export const CHEMISTRIES: readonly Chemistry[] = ['lipo', 'lipo_hv', 'li_ion']
/** Volts per cell, full and empty, as in Mission Planner's battery list. */
const CELL_V: Record<Chemistry, { full: number; empty: number }> = {
  lipo: { full: 4.2, empty: 3.3 },
  lipo_hv: { full: 4.35, empty: 3.3 },
  li_ion: { full: 4.1, empty: 2.8 },
}

export const MIN_PROP_IN = 3
export const MAX_PROP_IN = 40
/** The wiki gives values for 5 to 30 inch propellers; outside that the curves are an estimate. */
export const PUBLISHED_PROP_IN = { min: 5, max: 30 } as const
export const MIN_CELLS = 1
export const MAX_CELLS = 14

/** "Do not set an expo above 0.75 unless you have thrust stand data" (wiki; Mission Planner stops at 0.80). */
const MAX_THRUST_EXPO = 0.75
/** 4.6 and older hold the acceleration limits in centidegrees (`ATC_ACCEL_*_MAX`). */
const CDEG = 100
const LEGACY_CDEG = /^ATC_ACCEL_[RPY]_MAX$/

export interface TuneInput {
  prop_in: number
  cells: number
  chemistry: Chemistry
}

/** `battery` decides when the failsafe acts and whether the vehicle arms, so it starts unticked. */
export const TUNE_GROUPS = ['motors', 'filters', 'acceleration', 'battery'] as const
export type TuneGroup = (typeof TUNE_GROUPS)[number]

export interface TuneValue {
  /** The parameter's newest name. */
  name: string
  value: number
  group: TuneGroup
}

const round = (value: number, digits: number) => Number(value.toFixed(digits))

function valid(input: TuneInput): boolean {
  const { prop_in, cells } = input
  return (
    prop_in >= MIN_PROP_IN &&
    prop_in <= MAX_PROP_IN &&
    Number.isInteger(cells) &&
    cells >= MIN_CELLS &&
    cells <= MAX_CELLS
  )
}

/** The input once every field is filled in and in range; `null` until then. */
export function readInput(
  prop_in: number | null,
  cells: number | null,
  chemistry: Chemistry | undefined,
): TuneInput | null {
  if (prop_in === null || cells === null || chemistry === undefined) return null
  const input = { prop_in, cells, chemistry }
  return valid(input) ? input : null
}

export const isEstimate = (input: TuneInput) =>
  input.prop_in < PUBLISHED_PROP_IN.min || input.prop_in > PUBLISHED_PROP_IN.max

export function initialTune({ prop_in: d, cells, chemistry }: TuneInput): TuneValue[] {
  const gyro_hz = Math.max(20, Math.round(289.22 * d ** -0.838))
  const rate_hz = Math.max(10, gyro_hz / 2)
  // Whole deg/s², as Mission Planner rounds them (100 centidegrees).
  const accel_rp = Math.max(
    100,
    Math.round((-2.613267 * d ** 3 + 343.39216 * d ** 2 - 15083.7121 * d + 235771) / CDEG),
  )
  const accel_y = Math.max(80, Math.round((-900 * d + 36000) / CDEG))
  const expo = Math.min(MAX_THRUST_EXPO, round(0.15686 * Math.log(d) + 0.23693, 2))
  const cell = CELL_V[chemistry]
  const volts = (perCell: number, extra = 0) => round(perCell * cells + extra, 2)

  const group = (g: TuneGroup, values: Record<string, number>): TuneValue[] =>
    Object.entries(values).map(([name, value]) => ({ name, value, group: g }))
  return [
    ...group('motors', {
      MOT_THST_EXPO: expo,
      // Below the real hover thrust: "lower is safe".
      MOT_THST_HOVER: 0.2,
      MOT_BAT_VOLT_MAX: volts(cell.full),
      MOT_BAT_VOLT_MIN: volts(cell.empty),
      ATC_THR_MIX_MAN: 0.1,
    }),
    ...group('filters', {
      INS_GYRO_FILTER: gyro_hz,
      INS_ACCEL_FILTER: 10,
      ATC_RAT_RLL_FLTT: rate_hz,
      ATC_RAT_RLL_FLTE: 0,
      ATC_RAT_RLL_FLTD: rate_hz,
      ATC_RAT_PIT_FLTT: rate_hz,
      ATC_RAT_PIT_FLTE: 0,
      ATC_RAT_PIT_FLTD: rate_hz,
      ATC_RAT_YAW_FLTT: rate_hz,
      ATC_RAT_YAW_FLTE: 2,
    }),
    ...group('acceleration', {
      ATC_ACC_R_MAX: accel_rp,
      ATC_ACC_P_MAX: accel_rp,
      ATC_ACC_Y_MAX: accel_y,
    }),
    ...group('battery', {
      BATT_LOW_VOLT: volts(cell.empty + 0.3),
      BATT_CRT_VOLT: volts(cell.empty + 0.2),
      BATT_ARM_VOLT: volts(cell.empty + 0.3, (cells - 1) * 0.1),
    }),
  ]
}

export interface TuneRow {
  /** The name this vehicle uses. */
  name: string
  group: TuneGroup
  param: Param
  /** In the vehicle's own unit. */
  value: number
}

export interface TuneReview {
  /** Values the vehicle does not have yet. */
  rows: TuneRow[]
  /** How many are already right. */
  same: number
  /** Parameters this vehicle does not have (a battery monitor that is off, older firmware). */
  missing: string[]
}

/** Compares the calculated values with the vehicle's. */
export function reviewTune(values: readonly TuneValue[], params: readonly Param[]): TuneReview {
  const byName = new Map(params.map((p) => [p.name, p]))
  const review: TuneReview = { rows: [], same: 0, missing: [] }
  for (const v of values) {
    const name = resolveParam(v.name, (n) => byName.has(n))
    const param = name === null ? undefined : byName.get(name)
    if (!param) {
      review.missing.push(v.name)
      continue
    }
    const value = LEGACY_CDEG.test(param.name) ? v.value * CDEG : v.value
    if (sameValue(value, param)) review.same += 1
    else review.rows.push({ name: param.name, group: v.group, param, value })
  }
  return review
}

/** `AC_AttitudeControl_Multi.h`, for a vehicle that did not report its defaults. */
const DEFAULT_GAINS: Record<string, number> = {
  ATC_RAT_RLL_P: 0.135,
  ATC_RAT_RLL_I: 0.135,
  ATC_RAT_RLL_D: 0.0036,
  ATC_RAT_PIT_P: 0.135,
  ATC_RAT_PIT_I: 0.135,
  ATC_RAT_PIT_D: 0.0036,
  ATC_RAT_YAW_P: 0.18,
  ATC_RAT_YAW_I: 0.018,
  ATC_RAT_YAW_D: 0,
}

/** The rate gains that are not at their defaults: someone probably tuned this vehicle. */
export function tunedGains(params: readonly Param[]): string[] {
  return params
    .filter((p) => {
      const known = DEFAULT_GAINS[p.name]
      if (known === undefined || p.value === null) return false
      return p.default_value === null ? !sameValue(known, p) : isChanged(p)
    })
    .map((p) => p.name)
}
