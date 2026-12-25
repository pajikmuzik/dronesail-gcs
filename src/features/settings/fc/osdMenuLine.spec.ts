import { describe, expect, it } from 'vitest'
import type { Param, ParamMeta } from '@/services/paramsApi'
import {
  differs,
  draftOf,
  draftProblem,
  kindFor,
  lineOf,
  matchingNames,
  menuTextOf,
  suggest,
} from './osdMenuLine'

const param = (name: string, value: number | null, param_type: Param['param_type'] = 'float'): Param => ({
  name,
  value,
  param_type,
  index: 0,
  default_value: null,
})
const meta = (patch: Partial<ParamMeta>): ParamMeta => ({
  name: 'X',
  display_name: 'X',
  description: '',
  units: null,
  unit_text: null,
  min: null,
  max: null,
  increment: null,
  options: [],
  bits: [],
  reboot_required: false,
  read_only: false,
  advanced: false,
  ...patch,
})
const line = { param: 'ATC_RAT_RLL_P', kind: 'number', min: 0.01, max: 0.5, increment: 0.005 } as const

describe('choosing a parameter', () => {
  it('lists names that start with the text before those that contain it', () => {
    expect(matchingNames(['ACRO_RP_P', 'PILOT_ACC', 'ATC_ACC'], ' ac')).toEqual([
      'ACRO_RP_P',
      'PILOT_ACC',
      'ATC_ACC',
    ])
    expect(matchingNames(['A', 'B'], 'zz')).toEqual([])
  })

  it('knows the name list that fits, which differs between Copter and Plane', () => {
    expect(kindFor('SERVO12_FUNCTION', false)).toBe('servo_function')
    expect(kindFor('BATT_FS_LOW_ACT', false)).toBe('failsafe_action1')
    expect(kindFor('BATT_FS_LOW_ACT', true)).toBe('failsafe_action')
    expect(kindFor('FS_LONG_ACTN', true)).toBe('failsafe_action2')
    expect(kindFor('ATC_RAT_RLL_P', false)).toBe('number')
  })

  it('takes the documented range, or leaves the range to the vehicle', () => {
    const p = param('ATC_RAT_RLL_P', 0.1)
    expect(suggest(p, meta({ min: 0.01, max: 0.5, increment: 0.005 }), false).automatic).toBe(false)
    expect(suggest(p, meta({ min: 0.01, max: 0.5 }), false).automatic).toBe(true)
    // An integer steps by one; a list brings its own range.
    expect(suggest(param('INS_X', 1, 'int8'), meta({ min: 0, max: 5 }), false)).toMatchObject({
      automatic: false,
      increment: 1,
    })
    expect(suggest(param('RC7_OPTION', 0, 'int16'), meta({ min: 0, max: 5 }), false).automatic).toBe(true)
  })
})

describe('writing a line', () => {
  const names = new Set(['ATC_RAT_RLL_P'])
  it('asks the vehicle for the range with a step of 0', () => {
    expect(lineOf({ ...draftOf(line), automatic: true })).toEqual({ ...line, min: 0, max: 0, increment: 0 })
    expect(lineOf(draftOf(line))).toEqual(line)
  })
  it('refuses what the vehicle cannot use', () => {
    expect(draftProblem(draftOf(null), names)).toBe('param')
    expect(draftProblem({ ...draftOf(line), max: 0 }, names)).toBe('range')
    expect(draftProblem({ ...draftOf(line), increment: 0 }, names)).toBe('step')
    expect(draftProblem(draftOf(line), names)).toBeNull()
  })
  it('sees a change through the rounding of the vehicle', () => {
    expect(differs({ ...draftOf(line), min: Math.fround(0.01) }, line)).toBe(false)
    expect(differs({ ...draftOf(line), max: 0.6 }, line)).toBe(true)
    expect(differs(draftOf(line), null)).toBe(true)
  })
})

describe('the text of a line', () => {
  it('formats values as the vehicle does', () => {
    const text = (p: Param) => menuTextOf(line, p, undefined).value
    expect(text(param('P', 0.135))).toBe('0.135')
    expect(text(param('P', 0.0036))).toBe('0.0036')
    expect(text(param('P', 0))).toBe('0.000')
    expect(text(param('P', 7, 'int8'))).toBe('7')
    expect(text(param('P', null))).toBe('—')
    expect(menuTextOf(null, undefined, undefined).name).toBeNull()
  })
  it('names listed values and keeps them in the picture', () => {
    const m = meta({ options: [{ value: 41, label: 'ArmDisarm (4.2 and higher)' }] })
    const at = { ...line, kind: 'aux_function' } as const
    expect(menuTextOf(at, param('RC7_OPTION', 41, 'int16'), m).value).toBe('ARMDISARM (')
    expect(menuTextOf(at, param('RC7_OPTION', 9, 'int16'), m).value).toBe('9')
  })
})
