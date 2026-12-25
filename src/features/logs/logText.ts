import type { LogError, LogEventKind, LogOpenError } from '@/services/logsApi'
import { SEVERITY_RANK } from '@/stores/messages'
import { i18n } from '@/i18n'

/**
 * Texts for logs. ArduPilot logs events and errors as numbers
 * (`LogEvent`, `LogErrorSubsystem` and `LogErrorCode` in AP_Logger.h);
 * numbers this app does not know are shown as numbers.
 */
const { t, te } = i18n.global

export type EventTone = 'bad' | 'warn' | 'neutral'

/** Subsystems whose code is a mode number, not a kind of error. */
const FLIGHT_MODE = 10
/** Its code is the EKF core now in use. */
const EKF_PRIMARY = 24
/** Subsystems that only say "started" (any code) and "resolved" (0). */
const TRIGGERED = new Set([5, 6, 7, 8, 9, 17, 19, 20, 23, 25, 26, 27, 28, 29, 31])
const RESOLVED = 0
const FAILED_TO_INITIALISE = 1
const UNHEALTHY = 4

function errorState(subsystem: number, code: number): string {
  if (code === RESOLVED) return t('logs.error.resolved')
  const known = `logs.error.state.${subsystem}-${code}`
  if (te(known)) return t(known)
  if (TRIGGERED.has(subsystem)) return t('logs.error.triggered')
  if (code === FAILED_TO_INITIALISE) return t('logs.error.failedToStart')
  if (code === UNHEALTHY) return t('logs.error.unhealthy')
  return t('logs.error.code', { code })
}

export function eventText(what: LogEventKind): string {
  if (what.kind === 'text') return what.text
  if (what.kind === 'event') {
    const known = `logs.event.${what.id}`
    return te(known) ? t(known) : t('logs.events.unknown', { id: what.id })
  }
  const { subsystem, code } = what
  if (subsystem === FLIGHT_MODE) return t('logs.error.modeRefused', { number: code })
  if (subsystem === EKF_PRIMARY) return t('logs.error.ekfPrimary', { number: code })
  const known = `logs.error.subsystem.${subsystem}`
  return t('logs.error.text', {
    what: te(known) ? t(known) : t('logs.error.unknown', { subsystem }),
    state: errorState(subsystem, code),
  })
}

export function eventTone(what: LogEventKind): EventTone {
  if (what.kind === 'error') {
    if (what.subsystem === EKF_PRIMARY) return 'warn'
    return what.code === RESOLVED && what.subsystem !== FLIGHT_MODE ? 'neutral' : 'bad'
  }
  if (what.kind === 'text' && what.severity) {
    const rank = SEVERITY_RANK[what.severity]
    if (rank <= SEVERITY_RANK.error) return 'bad'
    if (rank === SEVERITY_RANK.warning) return 'warn'
  }
  return 'neutral'
}

/** The log's unit as shown ("deg/s" → "°/s"); unknown ones stay as they are. */
export function unitText(unit: string | null): string {
  if (!unit) return ''
  // Not `te`: a unit may hold a dot ("N.m"), which would read as a path.
  const known = i18n.global.tm('logs.unit') as Record<string, string>
  return Object.hasOwn(known, unit) ? t(`logs.unit['${unit}']`) : unit
}

/** "1:02:03", "2:03" or, with digits, "2:03.4": seconds from the start of the log. */
export function logTime(seconds: number, digits = 0): string {
  const scale = 10 ** digits
  // Rounded once, as a whole: 59.96 s is "1:00.0", never "0:60.0".
  const units = Math.round(Math.max(0, seconds) * scale)
  const whole = Math.floor(units / scale)
  const h = Math.floor(whole / 3600)
  const m = Math.floor((whole % 3600) / 60)
  const s = String(whole % 60).padStart(2, '0')
  const fraction = digits > 0 ? `.${String(units % scale).padStart(digits, '0')}` : ''
  return (h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`) + fraction
}

/** "512 B", "43 kB", "6.8 MB" (decimal units, as file managers on macOS show them). */
export function fileSize(bytes: number | null): string {
  if (bytes === null) return '—'
  if (bytes < 1000) return `${bytes} B`
  const [value, unit] =
    bytes < 1e6 ? [bytes / 1e3, 'kB'] : bytes < 1e9 ? [bytes / 1e6, 'MB'] : [bytes / 1e9, 'GB']
  return `${value.toFixed(value < 10 ? 1 : 0)} ${unit}`
}

export function dateTime(unixMs: number | null): string {
  if (unixMs === null) return '—'
  return new Date(unixMs).toLocaleString(undefined, {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  })
}

/** A number for a plot's legend: about four digits, without an exponent where possible. */
export function valueText(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  if (Number.isInteger(value) && Math.abs(value) < 1e9) return String(value)
  const size = Math.abs(value)
  if (size >= 1e7 || size < 1e-4) return value.toExponential(2)
  return value.toFixed(size >= 1000 ? 1 : size >= 100 ? 2 : size >= 1 ? 3 : 4)
}

/** A number on a plot's axis, with as many digits as the axis' step has. */
export function axisText(value: number, step: number): string {
  if (Math.abs(value) >= 1e7) return value.toExponential(2)
  let digits = 0
  while (digits < 8 && Math.abs(step * 10 ** digits - Math.round(step * 10 ** digits)) > 1e-6) digits++
  return value.toFixed(digits)
}

export function logErrorText(error: LogError): string {
  return error.kind === 'disk'
    ? t('logs.problem.disk', { message: error.message })
    : t(`logs.problem.${error.kind}`)
}

export function openErrorText(error: LogOpenError): string {
  return error.kind === 'unreadable' ? error.message : t(`logs.openProblem.${error.kind}`)
}
