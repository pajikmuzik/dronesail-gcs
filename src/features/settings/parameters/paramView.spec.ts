import { describe, expect, it } from 'vitest'
import type { Param } from '@/services/paramsApi'
import type { ParamMeta } from '@/services/paramsApi'
import {
  differsFromFile,
  FAVOURITES,
  filterParams,
  formatParamValue,
  groupOf,
  groupsOf,
  hasBit,
  isChanged,
  matchingOptions,
  metaWarnings,
  parseParamInput,
  readParamInput,
  sameValue,
  valueText,
  withBit,
} from './paramView'

function param(name: string, value: number, default_value: number | null = value): Param {
  return { name, value, param_type: 'float', index: 0, default_value }
}

const list = [
  param('BATT_CAPACITY', 5200, 3300),
  param('ATC_RAT_RLL_P', 0.135),
  param('ATC_RAT_PIT_P', 0.2, 0.135),
  param('FORMAT_VERSION', 120, null),
  param('SYSID', 1),
]

describe('parameter view', () => {
  it('groups by the prefix before the first underscore', () => {
    expect(groupOf('ATC_RAT_RLL_P')).toBe('ATC')
    expect(groupOf('SYSID')).toBe('SYSID')
    expect(groupsOf(list)).toEqual([
      { id: 'ATC', count: 2, changed: 1 },
      { id: 'BATT', count: 1, changed: 1 },
      { id: 'FORMAT', count: 1, changed: 0 },
      { id: 'SYSID', count: 1, changed: 0 },
    ])
  })

  it('counts a value as changed only against a known default', () => {
    expect(isChanged(list[0]!)).toBe(true)
    expect(isChanged(list[1]!)).toBe(false)
    expect(isChanged(list[3]!)).toBe(false)
  })

  it('filters by words, group and changed values, sorted by name', () => {
    const names = (q: Parameters<typeof filterParams>[1]) => filterParams(list, q).map((p) => p.name)
    expect(names({ search: '', group: null, filter: 'all' })).toEqual([
      'ATC_RAT_PIT_P',
      'ATC_RAT_RLL_P',
      'BATT_CAPACITY',
      'FORMAT_VERSION',
      'SYSID',
    ])
    expect(names({ search: 'rat p', group: null, filter: 'all' })).toEqual(['ATC_RAT_PIT_P', 'ATC_RAT_RLL_P'])
    expect(names({ search: '', group: 'ATC', filter: 'changed' })).toEqual(['ATC_RAT_PIT_P'])
    expect(names({ search: 'nothing', group: null, filter: 'all' })).toEqual([])
  })

  it('formats values without inventing digits', () => {
    expect(formatParamValue(5200, true)).toBe('5200')
    expect(formatParamValue(0.1, false)).toBe('0.1')
    expect(formatParamValue(null, false)).toBe('—')
  })

  it('reads typed values the way the core checks them', () => {
    expect(parseParamInput(' 0,5 ', 'float')).toEqual({ value: 0.5 })
    expect(parseParamInput('', 'float')).toEqual({ problem: { kind: 'empty' } })
    expect(parseParamInput('abc', 'float')).toEqual({ problem: { kind: 'not_number' } })
    expect(parseParamInput('1.5', 'int16')).toEqual({ problem: { kind: 'not_integer' } })
    expect(parseParamInput('128', 'int8')).toEqual({ problem: { kind: 'type_range', min: -128, max: 127 } })
    expect(parseParamInput('-2147483648', 'int32')).toEqual({ value: -2147483648 })
    // Only plain decimals: no thousands separators or radix prefixes.
    expect(parseParamInput('1,000', 'int32')).toEqual({ problem: { kind: 'ambiguous' } })
    expect(parseParamInput('0,125', 'float')).toEqual({ value: 0.125 })
    expect(parseParamInput('1,25', 'float')).toEqual({ value: 1.25 })
    expect(parseParamInput('1.000,5', 'float')).toEqual({ problem: { kind: 'not_number' } })
    expect(parseParamInput('0b11', 'int32')).toEqual({ problem: { kind: 'not_number' } })
    expect(parseParamInput('0x10', 'int32')).toEqual({ problem: { kind: 'not_number' } })
    expect(parseParamInput('1e3', 'int32')).toEqual({ value: 1000 })
    expect(parseParamInput('.5', 'float')).toEqual({ value: 0.5 })
    expect(parseParamInput('-0', 'float')).toEqual({ value: 0 })
    // Floats are checked as stored: the rounded FLT_MAX fits, beyond it does not.
    expect(parseParamInput('3.4028235e38', 'float')).toEqual({ value: 3.4028235e38 })
    expect(parseParamInput('3.5e38', 'float')).toMatchObject({ problem: { kind: 'type_range' } })
    expect(parseParamInput('1e-50', 'float')).toEqual({ problem: { kind: 'underflow' } })
    expect(parseParamInput('1e-40', 'float')).toEqual({ value: 1e-40 })
    expect(parseParamInput('16777217', 'int32')).toEqual({ problem: { kind: 'not_exact' } })
    expect(parseParamInput('16777216', 'int32')).toEqual({ value: 16777216 })
  })

  it('sets and clears bits up to bit 31', () => {
    expect(withBit(5, 0, false)).toBe(4)
    expect(withBit(4, 2, true)).toBe(4)
    // Signed types: the top bit is the sign, as ArduPilot stores it.
    expect(withBit(0, 31, true, 'int32')).toBe(-2147483648)
    expect(hasBit(-2147483648, 31)).toBe(true)
    expect(hasBit(-2147483648, 0)).toBe(false)
    expect(withBit(-2147483648, 31, false, 'int32')).toBe(0)
    expect(withBit(-2147483647, 0, false, 'int32')).toBe(-2147483648)
    expect(withBit(-2147483647, 1, true, 'int32')).toBe(-2147483645)
    expect(hasBit(-1, 0)).toBe(true)
    expect(hasBit(-1, 31)).toBe(true)
    expect(withBit(0, 7, true, 'int8')).toBe(-128)
    expect(withBit(-1, 0, false, 'int16')).toBe(-2)
    expect(withBit(0, 15, true, 'int16')).toBe(-32768)
    // A float holds a bitmask as a plain whole number.
    expect(withBit(0, 20, true, 'float')).toBe(1048576)
  })

  it('warns from the metadata without blocking', () => {
    const meta = { min: 0, max: 10, options: [{ value: 1, label: 'On' }], bits: [] } as unknown as ParamMeta
    expect(metaWarnings(11, meta)).toEqual({ outOfRange: true, notAnOption: true, unknownBits: false })
    expect(metaWarnings(1, meta)).toEqual({ outOfRange: false, notAnOption: false, unknownBits: false })
    expect(metaWarnings(99, undefined).outOfRange).toBe(false)
  })

  it('filters starred parameters and values that differ from a file', () => {
    const file = new Map([
      ['BATT_CAPACITY', 5200],
      ['ATC_RAT_RLL_P', 0.1],
    ])
    expect(differsFromFile(list[0]!, file)).toBe(false)
    expect(differsFromFile(list[1]!, file)).toBe(true)
    expect(differsFromFile(list[4]!, file)).toBe(false) // not in the file
    const base = { search: '', group: null, filter: 'all' as const }
    expect(filterParams(list, { ...base, filter: 'file', file }).map((p) => p.name)).toEqual([
      'ATC_RAT_RLL_P',
    ])
    const favourites = new Set(['SYSID', 'BATT_CAPACITY'])
    expect(filterParams(list, { ...base, group: FAVOURITES, favourites }).map((p) => p.name)).toEqual([
      'BATT_CAPACITY',
      'SYSID',
    ])
  })

  it('compares floats as the 32-bit value the vehicle stores', () => {
    const p = { ...list[1]!, value: Math.fround(0.135) }
    expect(differsFromFile(p, new Map([['ATC_RAT_RLL_P', 0.135]]))).toBe(false)
  })
})

describe('value field text', () => {
  const trainer = {
    name: 'ACRO_TRAINER',
    display_name: 'Acro Trainer',
    description: '',
    units: null,
    unit_text: null,
    min: null,
    max: null,
    increment: null,
    options: [
      { value: 0, label: 'Disabled' },
      { value: 1, label: 'Leveling' },
      { value: 2, label: 'Leveling and Limited' },
    ],
    bits: [],
    reboot_required: false,
    read_only: false,
    advanced: false,
  } as ParamMeta

  it('shows an option as "code: label" and a plain value as its number', () => {
    expect(valueText(2, true, trainer)).toBe('2: Leveling and Limited')
    expect(valueText(7, true, trainer)).toBe('7')
    expect(valueText(0.135, false, undefined)).toBe('0.135')
  })

  it('lists every option for empty or exact text, else the ones that match', () => {
    expect(matchingOptions('', trainer)).toHaveLength(3)
    expect(matchingOptions('2: Leveling and Limited', trainer)).toHaveLength(3)
    expect(matchingOptions('lev', trainer).map((o) => o.value)).toEqual([1, 2])
    expect(matchingOptions('0', trainer).map((o) => o.value)).toEqual([0])
    expect(matchingOptions('x', undefined)).toEqual([])
  })

  it('reads a code, a picked option, a number or a unique label', () => {
    expect(readParamInput('2: Leveling and Limited', 'int8', trainer)).toEqual({ value: 2 })
    expect(readParamInput(' 1 ', 'int8', trainer)).toEqual({ value: 1 })
    expect(readParamInput('disa', 'int8', trainer)).toEqual({ value: 0 })
    expect(readParamInput('lev', 'int8', trainer)).toEqual({ problem: { kind: 'not_number' } })
    expect(readParamInput('2.5', 'int8', trainer)).toEqual({ problem: { kind: 'not_integer' } })
  })
})

describe('comparing values', () => {
  const int = (value: number): Param => ({ name: 'N', value, param_type: 'int8', index: 0, default_value: 0 })

  it('compares integers exactly, not rounded', () => {
    expect(sameValue(3, int(3))).toBe(true)
    expect(sameValue(2.5, int(3))).toBe(false)
    expect(sameValue(0.1, param('F', 0.1))).toBe(true)
    expect(sameValue(0.10000000149, param('F', 0.1))).toBe(true)
  })
})
