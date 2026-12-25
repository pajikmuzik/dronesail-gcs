import type { Param, ParamMeta, ParamType } from '@/services/paramsApi'

/** Which rows the table shows. `file` needs a compared `.param` file. */
export type ParamFilter = 'all' | 'changed' | 'file'

/** The group id that stands for the pilot's starred parameters. */
export const FAVOURITES = '\u2605'

export interface ParamGroup {
  /** Name prefix up to the first underscore (`ATC` for `ATC_RAT_RLL_P`). */
  id: string
  count: number
  /** Parameters whose value differs from the firmware default. */
  changed: number
}

/**
 * Group of a parameter: its prefix up to the first underscore, the way
 * ArduPilot names its libraries (`ATC_`, `BATT_`, `SERVO`…). A name without
 * an underscore is its own group.
 */
export function groupOf(name: string): string {
  const cut = name.indexOf('_')
  return cut > 0 ? name.slice(0, cut) : name
}

/** True when the value differs from a known default; unknown defaults never count. */
export function isChanged(p: Param): boolean {
  return p.default_value !== null && p.default_value !== p.value
}

/** Groups in name order, with how many parameters each holds. */
export function groupsOf(params: readonly Param[]): ParamGroup[] {
  const map = new Map<string, ParamGroup>()
  for (const p of params) {
    const id = groupOf(p.name)
    const g = map.get(id) ?? { id, count: 0, changed: 0 }
    g.count += 1
    if (isChanged(p)) g.changed += 1
    map.set(id, g)
  }
  return [...map.values()].sort((a, b) => a.id.localeCompare(b.id))
}

export interface ParamQuery {
  /** Words that must all appear in the name or the display name, in any case. */
  search: string
  /** `null` for every group, {@link FAVOURITES} for the starred ones. */
  group: string | null
  filter: ParamFilter
  favourites?: ReadonlySet<string>
  /** Values from a compared `.param` file, by name. */
  file?: ReadonlyMap<string, number>
  meta?: ReadonlyMap<string, ParamMeta>
}

/** True when a compared file holds another value for the parameter. */
export function differsFromFile(p: Param, file: ReadonlyMap<string, number> | undefined): boolean {
  const v = file?.get(p.name)
  return v !== undefined && !sameValue(v, p)
}

/**
 * Compares as the vehicle stores it: floats as 32-bit floats, integers
 * exactly (a file's 2.5 for an integer parameter differs from 3; it is not
 * rounded into a match).
 */
export function sameValue(v: number, p: Param): boolean {
  if (p.value === null) return false
  return p.param_type === 'float' ? Math.fround(v) === Math.fround(p.value) : v === p.value
}

/** The rows to show, sorted by name. */
export function filterParams(params: readonly Param[], q: ParamQuery): Param[] {
  const words = q.search.trim().toUpperCase().split(/\s+/).filter(Boolean)
  const matches = (p: Param) => {
    if (words.length === 0) return true
    const display = q.meta?.get(p.name)?.display_name.toUpperCase() ?? ''
    return words.every((w) => p.name.includes(w) || display.includes(w))
  }
  const inGroup = (p: Param) =>
    q.group === null ||
    (q.group === FAVOURITES ? (q.favourites?.has(p.name) ?? false) : groupOf(p.name) === q.group)
  const passes = (p: Param) =>
    q.filter === 'all' || (q.filter === 'changed' ? isChanged(p) : differsFromFile(p, q.file))
  return params
    .filter((p) => inGroup(p) && passes(p) && matches(p))
    .sort((a, b) => a.name.localeCompare(b.name))
}

/** The smallest and largest value a parameter type holds. */
export function typeLimits(type: ParamType): { min: number; max: number } {
  switch (type) {
    case 'int8':
      return { min: -128, max: 127 }
    case 'int16':
      return { min: -32768, max: 32767 }
    case 'int32':
      return { min: -2147483648, max: 2147483647 }
    case 'float':
      return { min: -3.4028234663852886e38, max: 3.4028234663852886e38 }
  }
}

/** Why typed text is not a value the parameter can hold (mirrors the core, ADR 0007). */
export type InputProblem =
  | { kind: 'empty' }
  | { kind: 'not_number' }
  /** "1,000": a decimal comma or a thousands separator, so 1 or 1000. */
  | { kind: 'ambiguous' }
  /** Not zero, but too small for a 32-bit float: the vehicle would store 0. */
  | { kind: 'underflow' }
  | { kind: 'not_integer' }
  | { kind: 'type_range'; min: number; max: number }
  /** A whole number beyond ±2^24 that MAVLink's float value would round. */
  | { kind: 'not_exact' }

/**
 * A plain decimal number, with one `.` or `,` as the decimal mark and an
 * optional exponent. No thousands separators ("1,000" is not 1 or 1000)
 * and no `0x`/`0b`/`0o` forms, which `Number()` would otherwise take.
 */
const DECIMAL = /^[+-]?(\d+([.,]\d*)?|[.,]\d+)(e[+-]?\d+)?$/i

/** Reads what the pilot typed; a comma is accepted as the decimal mark. */
export function parseParamInput(
  text: string,
  type: ParamType,
): { value: number } | { problem: InputProblem } {
  const trimmed = text.trim()
  if (trimmed === '') return { problem: { kind: 'empty' } }
  if (!DECIMAL.test(trimmed)) return { problem: { kind: 'not_number' } }
  if (/^[+-]?0*[1-9]\d*,\d{3}$/.test(trimmed)) return { problem: { kind: 'ambiguous' } }
  const value = Number(trimmed.replace(',', '.'))
  if (!Number.isFinite(value)) return { problem: { kind: 'not_number' } }
  if (type !== 'float' && !Number.isInteger(value)) return { problem: { kind: 'not_integer' } }
  const { min, max } = typeLimits(type)
  // A float is checked as the vehicle will store it: "3.4028235e38" rounds
  // to the largest 32-bit float and fits; anything beyond becomes infinity.
  const stored = type === 'float' ? Math.fround(value) : value
  if (!Number.isFinite(stored) || stored < min || stored > max) {
    return { problem: { kind: 'type_range', min, max } }
  }
  // PARAM_SET carries every value as a 32-bit float; the core refuses the same.
  if (type !== 'float' && Math.fround(value) !== value) return { problem: { kind: 'not_exact' } }
  if (stored === 0 && value !== 0) return { problem: { kind: 'underflow' } }
  return { value: Object.is(value, -0) ? 0 : value }
}

/** Things the metadata says about a value; they warn but do not block (ADR 0007). */
export interface MetaWarnings {
  /** Outside the documented range. */
  outOfRange: boolean
  /** Not one of the documented options. */
  notAnOption: boolean
  /** Sets bits that have no documented meaning. */
  unknownBits: boolean
}

export function metaWarnings(value: number, meta: ParamMeta | undefined): MetaWarnings {
  if (!meta) return { outOfRange: false, notAnOption: false, unknownBits: false }
  const outOfRange = (meta.min !== null && value < meta.min) || (meta.max !== null && value > meta.max)
  const notAnOption =
    meta.options.length > 0 && meta.bits.length === 0 && !meta.options.some((o) => o.value === value)
  const known = meta.bits.reduce((m, b) => m | bitValue(b.bit), 0)
  const unknownBits = meta.bits.length > 0 && Number.isInteger(value) && (value & ~known) !== 0
  return { outOfRange, notAnOption, unknownBits }
}

/** `2^bit`, safe for bit 31 (a plain shift would turn negative). */
export function bitValue(bit: number): number {
  return 2 ** bit
}

/** Bits in each integer type; a float holds a bitmask as a plain whole number. */
const TYPE_BITS: Record<ParamType, number | null> = { int8: 8, int16: 16, int32: 32, float: null }

/** The value as an unsigned number of `width` bits (two's complement for negatives). */
function unsigned(value: number, width: number): number {
  const m = 2 ** width
  return ((value % m) + m) % m
}

/**
 * Whether a bit is set in an integer value. ArduPilot stores bitmasks in
 * signed types, so a set top bit arrives as a negative number (bit 31 of an
 * INT32 is -2147483648): read the value as its two's-complement bits.
 */
export function hasBit(value: number, bit: number): boolean {
  return Math.floor(unsigned(value, 32) / bitValue(bit)) % 2 === 1
}

/**
 * The value with one bit set or cleared, as the parameter's type holds it:
 * setting the top bit of an INT32 gives a negative number, the way the
 * vehicle stores and reports it.
 */
export function withBit(value: number, bit: number, on: boolean, type: ParamType = 'int32'): number {
  if (hasBit(value, bit) === on) return value
  const bits = unsigned(value, 32)
  const next = on ? bits + bitValue(bit) : bits - bitValue(bit)
  const width = TYPE_BITS[type]
  if (width === null) return next
  const fitted = unsigned(next, width)
  return fitted >= 2 ** (width - 1) ? fitted - 2 ** width : fitted
}

/** A value with its unit, for display ("2000 cm"); "—" when unknown. */
export function formatWithUnit(
  value: number | null,
  integer: boolean,
  units: string | null | undefined,
): string {
  const text = formatParamValue(value, integer)
  return units && text !== '—' ? `${text} ${units}` : text
}

/**
 * A value for display: integers without decimals, floats as the shortest
 * decimal the core sent. `null` (a value JSON could not carry) is "—".
 */
export function formatParamValue(value: number | null, integer: boolean): string {
  if (value === null || !Number.isFinite(value)) return '—'
  return integer ? String(Math.round(value)) : String(value)
}

/** True when the metadata lists named values (and the parameter is not a bitmask). */
export function hasOptions(meta: ParamMeta | undefined): boolean {
  return !!meta && meta.options.length > 0 && meta.bits.length === 0
}

/** How a value shows in its field: `2: Leveling and Limited` for a listed option, else the number. */
export function valueText(value: number | null, integer: boolean, meta: ParamMeta | undefined): string {
  const label = listedOptions(meta).find((o) => o.value === value)?.label
  const number = formatParamValue(value, integer)
  return label ? `${number}: ${label}` : number
}

export interface ListedOption {
  value: number
  label: string
}

/** The documented options with a usable value (none for a bitmask). */
export function listedOptions(meta: ParamMeta | undefined): ListedOption[] {
  if (!meta || !hasOptions(meta)) return []
  return meta.options.flatMap((o) => (o.value === null ? [] : [{ value: o.value, label: o.label }]))
}

/** The options whose code or label contains the typed text (every option for an empty or exact text). */
export function matchingOptions(text: string, meta: ParamMeta | undefined): ListedOption[] {
  const options = listedOptions(meta)
  const typed = text.trim().toLowerCase()
  if (typed === '' || options.some((o) => `${o.value}: ${o.label}`.toLowerCase() === typed)) return options
  return options.filter((o) => String(o.value) === typed || o.label.toLowerCase().includes(typed))
}

/**
 * Reads what the pilot typed in a value field: a number, a listed option as
 * shown (`2: Leveling…`), or enough of an option's name to pick exactly one.
 */
export function readParamInput(
  text: string,
  type: ParamType,
  meta: ParamMeta | undefined,
): { value: number } | { problem: InputProblem } {
  const shown = /^\s*(-?[\d.,]+)\s*:/.exec(text)
  if (shown) return parseParamInput(shown[1]!, type)
  const direct = parseParamInput(text, type)
  if ('value' in direct || !hasOptions(meta) || direct.problem.kind !== 'not_number') return direct
  const matches = matchingOptions(text, meta)
  return matches.length === 1 ? { value: matches[0]!.value } : direct
}
