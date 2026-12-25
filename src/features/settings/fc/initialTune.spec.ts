import { describe, expect, it } from 'vitest'
import type { Param } from '@/services/paramsApi'
import { initialTune, isEstimate, readInput, reviewTune, tunedGains, type TuneInput } from './initialTune'
import { rollPitchDifferences, rollPitchTwin } from './rollPitchLock'
import { LOCKED_ROLL_NAMES } from './tuningCards'

const param = (name: string, value: number | null, default_value: number | null = null): Param => ({
  name,
  value: value === null ? null : Math.fround(value),
  param_type: 'float',
  index: 0,
  default_value: default_value === null ? null : Math.fround(default_value),
})
const tune = (patch: Partial<TuneInput> = {}) =>
  Object.fromEntries(
    initialTune({ prop_in: 10, cells: 4, chemistry: 'lipo', ...patch }).map((v) => [v.name, v.value]),
  )

describe('initialTune', () => {
  it('gives Mission Planner’s values for its own example, 9 inch and 4S LiPo', () => {
    expect(tune({ prop_in: 9 })).toEqual({
      MOT_THST_EXPO: 0.58,
      MOT_THST_HOVER: 0.2,
      MOT_BAT_VOLT_MAX: 16.8,
      MOT_BAT_VOLT_MIN: 13.2,
      ATC_THR_MIX_MAN: 0.1,
      INS_GYRO_FILTER: 46,
      INS_ACCEL_FILTER: 10,
      ATC_RAT_RLL_FLTT: 23,
      ATC_RAT_RLL_FLTE: 0,
      ATC_RAT_RLL_FLTD: 23,
      ATC_RAT_PIT_FLTT: 23,
      ATC_RAT_PIT_FLTE: 0,
      ATC_RAT_PIT_FLTD: 23,
      ATC_RAT_YAW_FLTT: 23,
      ATC_RAT_YAW_FLTE: 2,
      ATC_ACC_R_MAX: 1259,
      ATC_ACC_P_MAX: 1259,
      ATC_ACC_Y_MAX: 279,
      BATT_LOW_VOLT: 14.4,
      BATT_CRT_VOLT: 14,
      BATT_ARM_VOLT: 14.7,
    })
  })

  // Wiki, "PID Controller Initial Setup".
  it.each([
    [5, 80, null],
    [10, 40, 1100],
    [20, 20, 500],
    [30, 20, 200],
  ])('stays close to the wiki at %d inches', (prop_in, gyro_hz, accel) => {
    const v = tune({ prop_in })
    expect(Math.abs(v.INS_GYRO_FILTER! - gyro_hz)).toBeLessThanOrEqual(5)
    if (accel !== null) expect(Math.abs(v.ATC_ACC_R_MAX! / accel - 1)).toBeLessThan(0.1)
  })

  it('never goes below the lowest filter and limits, nor above expo 0.75, for large propellers', () => {
    const v = tune({ prop_in: 40 })
    expect(v.INS_GYRO_FILTER).toBe(20)
    expect(v.ATC_RAT_RLL_FLTD).toBe(10)
    expect(v.ATC_ACC_Y_MAX).toBe(80)
    expect(v.ATC_ACC_R_MAX).toBeGreaterThanOrEqual(100)
    expect(v.MOT_THST_EXPO).toBe(0.75)
  })

  it('uses the cell voltages of the battery type', () => {
    const li = tune({ cells: 6, chemistry: 'li_ion' })
    expect([li.MOT_BAT_VOLT_MAX, li.MOT_BAT_VOLT_MIN]).toEqual([24.6, 16.8])
    expect([li.BATT_LOW_VOLT, li.BATT_CRT_VOLT, li.BATT_ARM_VOLT]).toEqual([18.6, 18, 19.1])
    expect(tune({ chemistry: 'lipo_hv' }).MOT_BAT_VOLT_MAX).toBe(17.4)
  })

  it('takes only complete input in range', () => {
    expect(readInput(null, 4, 'lipo')).toBeNull()
    expect(readInput(10, null, 'lipo')).toBeNull()
    expect(readInput(10, 4, undefined)).toBeNull()
    expect(readInput(2, 4, 'lipo')).toBeNull()
    expect(readInput(41, 4, 'lipo')).toBeNull()
    expect(readInput(10, 4.5, 'lipo')).toBeNull()
    expect(readInput(10, 15, 'lipo')).toBeNull()
    expect(readInput(10, 4, 'lipo')).toEqual({ prop_in: 10, cells: 4, chemistry: 'lipo' })
    expect(isEstimate({ prop_in: 5, cells: 4, chemistry: 'lipo' })).toBe(false)
    expect(isEstimate({ prop_in: 3, cells: 4, chemistry: 'lipo' })).toBe(true)
  })
})

describe('reviewTune', () => {
  const values = initialTune({ prop_in: 10, cells: 4, chemistry: 'lipo' })

  it('leaves out what is already right and names what the vehicle does not have', () => {
    const r = reviewTune(values, [param('MOT_THST_EXPO', 0.6), param('INS_GYRO_FILTER', 20)])
    expect(r.rows.map((x) => [x.name, x.value])).toEqual([['INS_GYRO_FILTER', 42]])
    expect(r.same).toBe(1)
    expect(r.missing).toContain('BATT_ARM_VOLT')
    expect(r.missing).not.toContain('MOT_THST_EXPO')
  })

  it('writes centidegrees to firmware that still has the old names', () => {
    const r = reviewTune(values, [param('ATC_ACCEL_R_MAX', 110000), param('ATC_ACC_P_MAX', 1100)])
    expect(r.rows.map((x) => [x.name, x.value])).toEqual([
      ['ATC_ACCEL_R_MAX', 116700],
      ['ATC_ACC_P_MAX', 1167],
    ])
  })
})

describe('tunedGains', () => {
  it('compares with the vehicle’s defaults, or ArduPilot’s when it did not report them', () => {
    expect(tunedGains([param('ATC_RAT_RLL_P', 0.135), param('ATC_RAT_YAW_D', 0)])).toEqual([])
    expect(tunedGains([param('ATC_RAT_RLL_P', 0.09)])).toEqual(['ATC_RAT_RLL_P'])
    // An airframe with its own defaults is not "tuned".
    expect(tunedGains([param('ATC_RAT_RLL_P', 0.09, 0.09)])).toEqual([])
    expect(tunedGains([param('ATC_RAT_RLL_P', 0.135, 0.09)])).toEqual(['ATC_RAT_RLL_P'])
    expect(tunedGains([param('ATC_RAT_RLL_P', null), param('ATC_RAT_RLL_FLTD', 7)])).toEqual([])
  })
})

describe('rollPitchLock', () => {
  it.each([
    ['ATC_RAT_RLL_P', 'ATC_RAT_PIT_P'],
    ['ATC_RAT_RLL_D_FF', 'ATC_RAT_PIT_D_FF'],
    ['ATC_ANG_RLL_P', 'ATC_ANG_PIT_P'],
    ['ATC_ACC_R_MAX', 'ATC_ACC_P_MAX'],
    ['ATC_ACCEL_R_MAX', 'ATC_ACCEL_P_MAX'],
    ['ATC_RATE_R_MAX', 'ATC_RATE_P_MAX'],
  ])('pairs %s with %s both ways', (roll, pitch) => {
    expect(rollPitchTwin(roll)).toBe(pitch)
    expect(rollPitchTwin(pitch)).toBe(roll)
  })

  it('pairs nothing else', () => {
    for (const name of ['ATC_RAT_YAW_P', 'ATC_ACC_Y_MAX', 'PSC_NE_POS_P', 'WP_SPD', 'ATC_ANGLE_MAX'])
      expect(rollPitchTwin(name)).toBeNull()
  })

  it('knows every pair on the page and finds the ones that differ', () => {
    expect(LOCKED_ROLL_NAMES).toHaveLength(14)
    const params = [
      param('ATC_RAT_RLL_P', 0.1),
      param('ATC_RAT_PIT_P', 0.12),
      param('ATC_RAT_RLL_I', 0.1),
      param('ATC_RAT_PIT_I', 0.1),
      param('ATC_RAT_RLL_D', 0.004),
    ]
    expect(rollPitchDifferences(params, LOCKED_ROLL_NAMES)).toEqual(['ATC_RAT_RLL_P'])
  })
})
