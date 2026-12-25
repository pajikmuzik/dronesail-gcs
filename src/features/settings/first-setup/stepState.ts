import type { VehicleTelemetry } from '@/services/gcsApi'
import { FrameClass } from '../fc/frameGeometry'
import { motorLayout, outputsOfMotors } from '../fc/motorLayout'
import { validPulse } from '../fc/rcCalibration'
import { decodeDeviceId } from '../shared/decodeDeviceId'
import { resolveParam } from '../shared/paramAliases'
import { ArmOptions, EstopOptions, auxConflicts, switchChannels } from './switches'
import { escKind, ioDshotProblem } from './esc'
import { FAILSAFES, FAILSAFE_OPTIONS, fliesOn } from './failsafes'
import { canHoldPosition, loiterOnSwitch, neverSaves, tuneChannels } from './quicktune'
import { rcInputPorts } from './receivers'

/**
 * What the first-setup guide knows about each step (ADR 0029), as pure
 * functions: the vehicle's values and telemetry in, a state with its reason
 * out. A step is a list of checks. A check is `done` only when the vehicle's
 * own values show it; what only the pilot can judge is `check` until they
 * confirm it, and a confirmation counts only for the values it was given for.
 */
export type CheckState = 'done' | 'check' | 'todo' | 'attention' | 'absent' | 'unknown'

export const STEP_IDS = [
  'frame',
  'accel',
  'receiver',
  'modes',
  'motors',
  'battery',
  'failsafes',
  'compass',
  'ready',
  'quicktune',
] as const
export type StepId = (typeof STEP_IDS)[number]

/** Questions only the pilot can answer. */
export type ConfirmId =
  | 'frame'
  | 'orientation'
  | 'level'
  | 'rc_range'
  | 'channels'
  | 'modes'
  | 'arm_sticks'
  | 'esc_calibrated'
  | 'motors'
  | 'voltage'
  | 'failsafes'
  | 'hover'
  | 'tuned'

export interface Check {
  /** i18n: `firstSetup.check.<id>.title` and `.<reason>`. */
  id: string
  state: CheckState
  reason: string
  /** Values for the text. */
  args?: Record<string, string | number>
  /** Set when the pilot can confirm it, also once confirmed (to take it back). */
  confirm?: ConfirmId
}
export interface Step {
  id: StepId
  state: CheckState
  checks: Check[]
}

export interface SetupFacts {
  /** A parameter by its newest name; `null` when the vehicle has none, or its value is unknown. */
  param: (name: string) => number | null
  /** The parameters are read. */
  loaded: boolean
  telemetry: VehicleTelemetry | null
  /** The vehicle is not heard now, so its telemetry says nothing. */
  lost: boolean
  armed: boolean
  /** The RC channels are late: no live input. */
  rcStale: boolean
  gpsStale: boolean
  /** The pre-arm result is late. */
  healthStale: boolean
  /** Written settings wait for a reboot. */
  rebootPending: boolean
  confirmed: (id: ConfirmId) => boolean
}

/** The parameters a confirmation stands on: when one changes, it no longer counts. */
export function confirmParams(id: ConfirmId): readonly string[] {
  const outputs = Array.from({ length: 16 }, (_, i) => `SERVO${i + 1}_FUNCTION`)
  switch (id) {
    case 'frame':
      return ['FRAME_CLASS', 'FRAME_TYPE']
    case 'orientation':
      return ['AHRS_ORIENTATION']
    case 'level':
      return ['AHRS_ORIENTATION', 'AHRS_TRIM_X', 'AHRS_TRIM_Y']
    case 'rc_range':
      return [1, 2, 3, 4].flatMap((n) => [`RC${n}_MIN`, `RC${n}_MAX`])
    case 'channels':
      return [
        'RCMAP_ROLL',
        'RCMAP_PITCH',
        'RCMAP_THROTTLE',
        'RCMAP_YAW',
        ...[1, 2, 3, 4].map((n) => `RC${n}_REVERSED`),
      ]
    case 'modes':
      return ['FLTMODE_CH', ...[1, 2, 3, 4, 5, 6].map((n) => `FLTMODE${n}`)]
    case 'arm_sticks':
      return ['ARMING_RUDDER']
    case 'esc_calibrated':
      return ['MOT_PWM_TYPE', 'MOT_PWM_MIN', 'MOT_PWM_MAX']
    case 'motors':
      return [
        'FRAME_CLASS',
        'FRAME_TYPE',
        'MOT_PWM_TYPE',
        'SERVO_BLH_RVMASK',
        // Which outputs go out over CAN, and the number of the first ESC there.
        ...[1, 2].flatMap((n) => [`CAN_D${n}_UC_ESC_BM`, `CAN_D${n}_UC_ESC_OF`]),
        ...outputs,
      ]
    case 'voltage':
      return ['BATT_MONITOR', 'BATT_VOLT_MULT']
    case 'failsafes':
      return [...FAILSAFES.map((f) => f.name), FAILSAFE_OPTIONS]
    case 'hover':
      return [...confirmParams('motors'), ...confirmParams('orientation')]
    case 'tuned':
      return ['RLL', 'PIT', 'YAW'].flatMap((axis) => ['P', 'I', 'D'].map((g) => `ATC_RAT_${axis}_${g}`))
  }
}

/** The values behind a confirmation as the vehicle has them now. */
export function confirmBasis(
  id: ConfirmId,
  values: ReadonlyMap<string, number | null>,
): Record<string, number> {
  const basis: Record<string, number> = {}
  for (const wanted of confirmParams(id)) {
    const name = resolveParam(wanted, (n) => values.has(n))
    const value = name === null ? null : values.get(name)
    if (name !== null && value !== null && value !== undefined) basis[name] = value
  }
  return basis
}

/** A confirmation still counts when the vehicle has exactly the values it was given for. */
export function stillHolds(given: Readonly<Record<string, number>>, now: Readonly<Record<string, number>>) {
  const names = Object.keys(now)
  return (
    names.length > 0 &&
    names.length === Object.keys(given).length &&
    names.every((n) => given[n] !== undefined && Math.fround(given[n]) === Math.fround(now[n]!))
  )
}

/** `FRAME_CLASS` values of helicopters: their setup is a different one. */
const HELICOPTERS: readonly (number | null)[] = [FrameClass.Heli, FrameClass.HeliDual, FrameClass.HeliQuad]
export const isHelicopter = (param: SetupFacts['param']) => HELICOPTERS.includes(param('FRAME_CLASS'))

// ---- steps ---------------------------------------------------------------------

const ask = (f: SetupFacts, id: string, confirm: ConfirmId, args?: Check['args']): Check =>
  f.confirmed(confirm)
    ? { id, state: 'done', reason: 'confirmed', confirm, args }
    : { id, state: 'check', reason: 'check', confirm, args }

function frame(f: SetupFacts): Check[] {
  const cls = f.param('FRAME_CLASS')
  return [
    cls === null || cls === FrameClass.Undefined
      ? { id: 'frame', state: 'todo', reason: 'todo' }
      : ask(f, 'frame', 'frame'),
    ask(f, 'orientation', 'orientation'),
  ]
}

function accel(f: SetupFacts): Check[] {
  const calibrated = ['INS_ACCOFFS_X', 'INS_ACCOFFS_Y', 'INS_ACCOFFS_Z'].some((n) => (f.param(n) ?? 0) !== 0)
  return [
    { id: 'accel', state: calibrated ? 'done' : 'todo', reason: calibrated ? 'done' : 'todo' },
    // A stored trim may come from before the board's orientation was corrected: only the pilot can tell.
    ask(f, 'level', 'level'),
  ]
}

/** ArduPilot's defaults for `RCn_MIN` and `RCn_MAX`: nobody calibrated them. */
const RC_DEFAULT_MIN_US = 1100
const RC_DEFAULT_MAX_US = 1900
const STICK_CHANNELS = [1, 2, 3, 4]

function receiver(f: SetupFacts): Check[] {
  const ports = rcInputPorts(f.param)
  const rc = f.telemetry?.rc ?? null
  const pulses = rc?.channels_us.filter(validPulse).length ?? 0
  const live = !f.rcStale && pulses >= STICK_CHANNELS.length
  const input: Check =
    ports.length > 1
      ? { id: 'rcInput', state: 'attention', reason: 'ports', args: { ports: ports.join(', ') } }
      : f.lost
        ? { id: 'rcInput', state: 'unknown', reason: 'lost' }
        : !live
          ? { id: 'rcInput', state: 'todo', reason: 'todo' }
          : rc?.maybe_old
            ? { id: 'rcInput', state: 'attention', reason: 'maybeOld' }
            : { id: 'rcInput', state: 'done', reason: 'done', args: { count: pulses } }
  const ranged = STICK_CHANNELS.every(
    (n) =>
      (f.param(`RC${n}_MIN`) ?? RC_DEFAULT_MIN_US) !== RC_DEFAULT_MIN_US ||
      (f.param(`RC${n}_MAX`) ?? RC_DEFAULT_MAX_US) !== RC_DEFAULT_MAX_US,
  )
  return [
    input,
    ranged ? { id: 'rcRange', state: 'done', reason: 'done' } : ask(f, 'rcRange', 'rc_range'),
    ask(f, 'channels', 'channels'),
  ]
}

function modes(f: SetupFacts): Check[] {
  const channel = f.param('FLTMODE_CH') ?? 0
  const checks: Check[] = [
    channel < 1 ? { id: 'modes', state: 'todo', reason: 'todo' } : ask(f, 'modes', 'modes', { channel }),
  ]
  const arm = switchChannels(f.param, ArmOptions)
  checks.push(
    arm.length > 0
      ? { id: 'armSwitch', state: 'done', reason: 'done', args: { channel: arm.join(', ') } }
      : ask(f, 'armSwitch', 'arm_sticks'),
  )
  const stop = switchChannels(f.param, EstopOptions)
  checks.push(
    stop.length > 0
      ? { id: 'estop', state: 'done', reason: 'done', args: { channel: stop.join(', ') } }
      : { id: 'estop', state: 'todo', reason: 'todo' },
  )
  const conflict = auxConflicts(f.param)[0]
  if (conflict)
    checks.push({
      id: 'switchConflict',
      state: 'attention',
      reason: conflict.kind,
      args: { channels: conflict.channels.join(', ') },
    })
  return checks
}

/** The output functions this frame needs, or `null` for a frame the app has no table for. */
export function neededMotors(param: SetupFacts['param']): readonly number[] | null {
  const cls = param('FRAME_CLASS')
  // `AP_MotorsTri`: motors 1, 2 and 4, and the tail servo as "Motor 7".
  if (cls === FrameClass.Tri) return [1, 2, 4, 7]
  return motorLayout(cls, param('FRAME_TYPE'))?.map((m) => m.motor) ?? null
}

function motors(f: SetupFacts): Check[] {
  const needed = neededMotors(f.param)
  const outputs = outputsOfMotors(f.param)
  const missing = needed?.filter((m) => (outputs.get(m) ?? []).length === 0) ?? []
  // Counted here, not by the guided mapping: that one skips coaxial frames and tricopters.
  const doubled = needed?.find((m) => (outputs.get(m) ?? []).length > 1)
  const checks: Check[] = []
  if (needed === null) checks.push({ id: 'outputs', state: 'unknown', reason: 'noTable' })
  else if (missing.length > 0)
    checks.push({
      id: 'outputs',
      state: 'attention',
      reason: 'missing',
      args: { motors: missing.join(', ') },
    })
  else if (doubled !== undefined)
    checks.push({
      id: 'outputs',
      state: 'attention',
      reason: 'doubled',
      args: { motor: doubled, outputs: outputs.get(doubled)!.join(', ') },
    })
  else checks.push({ id: 'outputs', state: 'done', reason: 'done' })

  const kind = escKind(f.param)
  const io = ioDshotProblem(f.param)
  if (kind === null) checks.push({ id: 'esc', state: 'unknown', reason: 'unknown' })
  else if (kind === 'dshot' && io) checks.push({ id: 'esc', state: 'attention', reason: `io_${io}` })
  else if (kind === 'pwm') checks.push(ask(f, 'escRange', 'esc_calibrated'))
  else checks.push({ id: 'esc', state: 'done', reason: kind })
  checks.push(ask(f, 'motors', 'motors'))
  return checks
}

function battery(f: SetupFacts): Check[] {
  if ((f.param('BATT_MONITOR') ?? 0) === 0)
    return [{ id: 'monitor', state: 'todo', reason: 'todo' }, startingValues(f)]
  const volts = f.param('BATT_LOW_VOLT') ?? 0
  const critical = f.param('BATT_CRT_VOLT') ?? 0
  return [
    ask(f, 'monitor', 'voltage'),
    startingValues(f),
    volts > 0 && critical > 0
      ? { id: 'voltages', state: 'done', reason: 'done', args: { low: volts, critical } }
      : { id: 'voltages', state: 'todo', reason: 'todo' },
  ]
}
/** `MOT_BAT_VOLT_MAX` is 0 (voltage compensation off) until somebody sets it for the battery. */
function startingValues(f: SetupFacts): Check {
  const set = (f.param('MOT_BAT_VOLT_MAX') ?? 0) > 0
  return { id: 'startingValues', state: set ? 'done' : 'todo', reason: set ? 'done' : 'todo' }
}

function failsafes(f: SetupFacts): Check[] {
  const present = FAILSAFES.filter((s) => f.param(s.name) !== null)
  if (present.length === 0) return [{ id: 'failsafes', state: 'unknown', reason: 'unknown' }]
  const limit = batteryLimit(f)
  if (present.every((s) => s.land.includes(f.param(s.name)!)) && !fliesOn(f.param(FAILSAFE_OPTIONS)))
    return [{ id: 'failsafes', state: 'done', reason: 'done' }, limit]
  const off = present.filter((s) => s.required && f.param(s.name) === 0)
  return off.length > 0
    ? [
        { id: 'failsafes', state: 'todo', reason: 'todo', args: { list: off.map((s) => s.name).join(', ') } },
        limit,
      ]
    : [ask(f, 'failsafes', 'failsafes'), limit]
}
/**
 * Without a monitor the battery failsafes do not exist on the vehicle; without
 * a limit they never act. Limits in mAh do not count: they act only with a
 * current sensor (`AP_BattMonitor_Backend::check_failsafe_types`), which the
 * parameters do not show for every monitor.
 */
function batteryLimit(f: SetupFacts): Check {
  if (f.param('BATT_FS_LOW_ACT') === null || f.param('BATT_FS_CRT_ACT') === null)
    return { id: 'batteryLimit', state: 'todo', reason: 'noMonitor' }
  const set = (level: string) => (f.param(`BATT_${level}_VOLT`) ?? 0) > 0
  const both = set('LOW') && set('CRT')
  return { id: 'batteryLimit', state: both ? 'done' : 'todo', reason: both ? 'done' : 'noLimit' }
}

/** `EK3_SRC1_YAW`: 1 = compass. */
const YAW_FROM_COMPASS = 1
function compass(f: SetupFacts): Check[] {
  const fitted = f.param('COMPASS_ENABLE') !== 0
  const id = decodeDeviceId(f.param('COMPASS_DEV_ID'), 'compass')
  const offsets = ['COMPASS_OFS_X', 'COMPASS_OFS_Y', 'COMPASS_OFS_Z']
  const checks: Check[] = []
  if (!fitted) {
    checks.push(
      f.param('EK3_SRC1_YAW') === YAW_FROM_COMPASS
        ? { id: 'compass', state: 'attention', reason: 'yawSource' }
        : { id: 'compass', state: 'absent', reason: 'absent' },
    )
  } else if (!id) checks.push({ id: 'compass', state: 'attention', reason: 'notFound' })
  else {
    const done = offsets.some((n) => (f.param(n) ?? 0) !== 0)
    checks.push({ id: 'compass', state: done ? 'done' : 'todo', reason: done ? 'done' : 'todo' })
  }

  const gps = f.telemetry?.gps ?? null
  if (f.param('GPS1_TYPE') === 0) checks.push({ id: 'gps', state: 'absent', reason: 'absent' })
  else if (f.lost || f.gpsStale) checks.push({ id: 'gps', state: 'unknown', reason: 'lost' })
  else if (!gps || gps.fix === 'no_gps') checks.push({ id: 'gps', state: 'attention', reason: 'notFound' })
  else {
    const fixed = gps.fix !== 'no_fix' && gps.fix !== 'fix2d'
    checks.push({ id: 'gps', state: fixed ? 'done' : 'todo', reason: fixed ? 'done' : 'todo' })
  }
  return checks
}

function ready(f: SetupFacts): Check[] {
  const checks: Check[] = []
  if (f.rebootPending) checks.push({ id: 'reboot', state: 'todo', reason: 'todo' })
  const prearm = f.lost || f.healthStale ? null : (f.telemetry?.health?.prearm ?? null)
  if (f.armed || prearm === null)
    checks.push({ id: 'prearm', state: 'unknown', reason: f.armed ? 'armed' : 'unknown' })
  else if (prearm === 'passing') checks.push({ id: 'prearm', state: 'done', reason: 'done' })
  else
    checks.push({ id: 'prearm', state: 'attention', reason: prearm === 'failing' ? 'failing' : 'disabled' })
  checks.push(ask(f, 'hover', 'hover'))
  return checks
}

function quicktune(f: SetupFacts): Check[] {
  const tuned = ask(f, 'tuned', 'tuned')
  if (tuned.state === 'done') return [tuned]
  const scripting = f.param('SCR_ENABLE')
  // Firmware for boards with up to 1 MB of flash has no scripting (`AP_Scripting_config.h`).
  if (scripting === null) return [{ id: 'script', state: 'absent', reason: 'noScripting' }]
  if (!canHoldPosition(f.param)) return [{ id: 'script', state: 'absent', reason: 'noPosition' }]
  const enabled = f.param('QUIK_ENABLE')
  const script: Check =
    enabled === null
      ? { id: 'script', state: 'todo', reason: 'todo' }
      : enabled < 1
        ? { id: 'script', state: 'todo', reason: 'off' }
        : { id: 'script', state: 'done', reason: 'done' }
  const [channel] = tuneChannels(f.param)
  const tuneSwitch: Check =
    channel === undefined
      ? { id: 'tuneSwitch', state: 'todo', reason: 'todo' }
      : neverSaves(f.param)
        ? { id: 'tuneSwitch', state: 'attention', reason: 'neverSaves' }
        : { id: 'tuneSwitch', state: 'done', reason: 'done', args: { channel } }
  const loiter = loiterOnSwitch(f.param)
  return [
    script,
    tuneSwitch,
    { id: 'loiter', state: loiter ? 'done' : 'todo', reason: loiter ? 'done' : 'todo' },
    tuned,
  ]
}

const CHECKS: Record<StepId, (f: SetupFacts) => Check[]> = {
  frame,
  accel,
  receiver,
  modes,
  motors,
  battery,
  failsafes,
  compass,
  ready,
  quicktune,
}

/** The state that matters most decides the step; "not on this drone" only when all of it is. */
const ORDER: readonly CheckState[] = ['attention', 'todo', 'check', 'unknown', 'done']
export function worst(checks: readonly Check[]): CheckState {
  if (checks.length > 0 && checks.every((c) => c.state === 'absent')) return 'absent'
  return ORDER.find((s) => checks.some((c) => c.state === s)) ?? 'unknown'
}

export function stepsOf(facts: SetupFacts): Step[] {
  return STEP_IDS.map((id) => {
    if (!facts.loaded) return { id, state: 'unknown', checks: [] }
    const checks = CHECKS[id](facts)
    return { id, state: worst(checks), checks }
  })
}

const OPEN: readonly CheckState[] = ['attention', 'todo', 'check', 'unknown']
/** The first step that still needs something. */
export const firstOpen = (steps: readonly Step[]) => steps.find((s) => OPEN.includes(s.state)) ?? null
/** The check to name for a step in the overview. */
export const mainCheck = (step: Step) => step.checks.find((c) => c.state === step.state) ?? null
