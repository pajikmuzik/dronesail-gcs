import type { Param, ParamMeta } from '@/services/paramsApi'
import type { OsdMenuKind, OsdMenuLine } from '@/services/osdApi'
import { listedOptions } from '../parameters/paramView'
import { MENU_VALUE_COL, type MenuText } from './osdLayout'

/** What a menu line shows and how a new one is suggested (ADR 0014). */

export const OSD_MENU_KINDS: readonly OsdMenuKind[] = [
  'number',
  'serial_protocol',
  'servo_function',
  'aux_function',
  'flight_mode',
  'failsafe_action',
  'failsafe_action1',
  'failsafe_action2',
]

/** Longest parameter name (`AP_MAX_NAME_SIZE`). */
export const PARAM_NAME_MAX = 16
/** Parameters listed at a time while searching. */
export const MATCHES_MAX = 40

/** Parameters for a menu line: names that start with the text first, then those that contain it. */
export function matchingNames(names: readonly string[], text: string): string[] {
  const q = text.trim().toUpperCase()
  const starts = names.filter((n) => n.startsWith(q))
  const contains = q === '' ? [] : names.filter((n) => !n.startsWith(q) && n.includes(q))
  return [...starts, ...contains].slice(0, MATCHES_MAX)
}

/**
 * The firmware's name list that fits a parameter (`AP_OSD_ParamSetting::Type`).
 * The three failsafe lists mean different things on Copter and Plane.
 */
export function kindFor(name: string, isPlane: boolean): OsdMenuKind {
  if (/^SERIAL\d_PROTOCOL$/.test(name)) return 'serial_protocol'
  if (/^SERVO\d+_FUNCTION$/.test(name)) return 'servo_function'
  if (/^RC\d+_OPTION$/.test(name)) return 'aux_function'
  if (/^FLTMODE\d$/.test(name)) return 'flight_mode'
  const isBattery = /^BATT\w?_FS_(LOW|CRT)_ACT$/.test(name)
  if (isPlane) {
    if (isBattery) return 'failsafe_action'
    if (name === 'FS_SHORT_ACTN') return 'failsafe_action1'
    if (name === 'FS_LONG_ACTN') return 'failsafe_action2'
    return 'number'
  }
  if (isBattery) return 'failsafe_action1'
  if (name === 'FS_THR_ENABLE') return 'failsafe_action2'
  return 'number'
}

/** A line being edited; with `automatic` the vehicle chooses the range and step. */
export interface MenuDraft {
  param: string
  kind: OsdMenuKind
  automatic: boolean
  min: number | null
  max: number | null
  increment: number | null
}

export function draftOf(line: OsdMenuLine | null): MenuDraft {
  if (!line) return { param: '', kind: 'number', automatic: true, min: null, max: null, increment: null }
  return { ...line, automatic: line.kind !== 'number' }
}

/** A new parameter on a line: its documented range if it has one, else the vehicle's choice. */
export function suggest(param: Param, meta: ParamMeta | undefined, isPlane: boolean): MenuDraft {
  const kind = kindFor(param.name, isPlane)
  const min = meta?.min ?? null
  const max = meta?.max ?? null
  const increment = meta?.increment ?? (param.param_type === 'float' ? null : 1)
  const known = kind === 'number' && min !== null && max !== null && increment !== null
  return { param: param.name, kind, automatic: !known, min, max, increment }
}

export type DraftProblem = 'param' | 'range' | 'step'

export function draftProblem(draft: MenuDraft, names: ReadonlySet<string>): DraftProblem | null {
  if (!names.has(draft.param)) return 'param'
  if (draft.automatic) return null
  if (draft.min === null || draft.max === null || draft.min >= draft.max) return 'range'
  if (draft.increment === null || draft.increment <= 0) return 'step'
  return null
}

/** What is sent; a step of 0 asks the vehicle to choose range and step. */
export function lineOf(draft: MenuDraft): OsdMenuLine {
  const { param, kind, automatic, min, max, increment } = draft
  return automatic ? { param, kind, min: 0, max: 0, increment: 0 } : { param, kind, min, max, increment }
}

/** Whether writing the draft would change the line. */
export function differs(draft: MenuDraft, line: OsdMenuLine | null): boolean {
  if (!line || draft.param !== line.param || draft.kind !== line.kind) return true
  if (draft.automatic) return line.kind === 'number'
  const same = (a: number | null, b: number | null) =>
    a !== null && b !== null && Math.fround(a) === Math.fround(b)
  return !(same(draft.min, line.min) && same(draft.max, line.max) && same(draft.increment, line.increment))
}

/** Cells from the value's column to the right edge. */
const VALUE_COLS = 30 - MENU_VALUE_COL

/**
 * The line as the vehicle draws it (`AP_OSD_ParamScreen::draw_parameter`).
 * Named values use the firmware's own short names, which it does not send:
 * the documented name in capitals stands in for them.
 */
export function menuTextOf(
  line: OsdMenuLine | null,
  param: Param | undefined,
  meta: ParamMeta | undefined,
): MenuText {
  if (!line) return { name: null, value: '' }
  const v = param?.value ?? null
  if (v === null) return { name: line.param, value: '—' }
  if (line.kind !== 'number') {
    const name = listedOptions(meta).find((o) => o.value === v)?.label
    return { name: line.param, value: (name ?? String(v)).toUpperCase().slice(0, VALUE_COLS) }
  }
  if (param?.param_type !== 'float') return { name: line.param, value: String(v) }
  return { name: line.param, value: v.toFixed(v !== 0 && Math.abs(v) < 0.01 ? 4 : 3) }
}
