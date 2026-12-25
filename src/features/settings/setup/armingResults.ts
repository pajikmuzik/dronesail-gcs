import type { PrearmState } from '@/bindings'
import { ARMING_CHECKS } from './armingChecks'
import type { PrearmReport } from './setupStatus'

/**
 * Which arming checks pass. ArduPilot doesn't report that per check: it gives
 * one result for all of them (`SYS_STATUS`) and a text for each failure,
 * without the check's name. So a text is matched to its check by its wording
 * in `AP_Arming.cpp`, `AP_Arming_Copter.cpp` and the libraries they ask, and
 * whatever can't be told apart is `unknown`, never `pass`.
 */
export type CheckKey = (typeof ARMING_CHECKS)[number]['key']
export type CheckState = 'pass' | 'fail' | 'off' | 'unknown'
export interface CheckResult {
  state: CheckState
  /** The vehicle's text for a failure. */
  reason?: string
}

/** First match counts, so the special wordings come before the general ones. */
const WORDING: readonly (readonly [RegExp, CheckKey])[] = [
  [/^Baro: |^Altitude disparity/, 'baro'],
  [/^Airspeed: /, 'airspeed'],
  [/^GPS \d+ still configuring/, 'gpsConfig'],
  [/^Compass|^Check mag field/, 'compass'],
  [
    /^GPS (\d|positions|and AHRS|blending)|^GPS\[|^AHRS: waiting for home|^High GPS HDOP|^GPS_AUTO_SWITCH/,
    'gps',
  ],
  [/^FFT /, 'fft'],
  [/^Gyros |^(3D )?Accels? |^temperature cal running|^Batch sampling|^EKF attitude is bad|^Leaning/, 'ins'],
  // "Battery failsafe" belongs to the voltage check in Copter (`AP_Arming_Copter::board_voltage_checks`).
  [/^Battery failsafe|^Board \(|^Servo voltage/, 'voltage'],
  [/^Battery \d/, 'battery'],
  [/^Logging |^No SD card|^Downloading logs/, 'logging'],
  [/^Safety Switch/, 'switch'],
  [
    /^Radio failsafe|^RC |^RC\d+_(MIN|MAX) |^(Throttle|Collective) (below|too)|is not neutral$|radio (min|max) too/,
    'rc',
  ],
  [/^Mission: |^Missing mission item|rally|^Mode requires mission|^Failed to open .*mission/i, 'mission'],
  [/^Rangefinder |^RNGFND\d+_PIN/, 'rangefinder'],
  [/^Camera not ready|^Mount: /, 'camera'],
  [/auxiliary authori[sz]/i, 'auxAuth'],
  [/^VisOdom: /, 'vision'],
  [/^OSD_TYPE2 /, 'osd'],
  [
    /^Param storage failed|^Main loop slow|^Terrain out of memory|^ADSB out of memory|^heater temp|^Scripting: |^DroneCAN: |^PiccoloCAN|^Same rfnd/,
    'system',
  ],
  [
    /^parameter storage full|^Duplicate Aux|^Mode channel and RC|^terrain (disabled|required)|^Check (FS_|ACRO_|PILOT_)|^FS_GCS_ENABLE|^Invalid MultiCopter|^RTL_ALT_TYPE|^Bad parameter: |^ADSB threat|^Proximity \d|^CrashDump/,
    'parameters',
  ],
]

/**
 * Failures that belong to no check that can be turned off and don't keep the
 * others from running. Any other unmatched text might: with a motor or
 * switch problem ArduPilot stops before the rest (`AP_Arming_Copter::run_pre_arm_checks`).
 */
const BASIC =
  /^AHRS|^EKF \w+ variance|^Need (Position|Alt) Estimate|^GPS glitching|^GCS failsafe on|[Ff]ence|^SERVO\d+_|^Motors Emergency Stopped|^Multiple SERIAL|^OpenDroneID: |^Vehicle breaching/

/** Checks that aren't reached when another one fails first (`ins_checks`, `system_checks`). */
const HIDES: Partial<Record<CheckKey, CheckKey>> = { ins: 'fft', system: 'parameters' }

export function checkOf(reason: string): CheckKey | 'basic' | null {
  return WORDING.find(([wording]) => wording.test(reason))?.[1] ?? (BASIC.test(reason) ? 'basic' : null)
}

/** ArduPilot repeats its reasons every 30 s (`PREARM_DISPLAY_PERIOD`); older ones may be over. */
export const REPORT_VALID_MS = 40_000

export interface ArmingFacts {
  /** The vehicle's result for all checks; `null` when there is none to go by (link lost, armed, not reported). */
  prearm: PrearmState | null
  /** When that result was received. */
  prearmAtUnixMs: number
  report: PrearmReport | null
  /** Bits of the checks the vehicle skips. */
  off: ReadonlySet<number>
  /** Only what the vehicle said after this counts (the setting changed, or it restarted). */
  notBeforeUnixMs: number
  nowUnixMs: number
}

export function checkResults(facts: ArmingFacts): Map<CheckKey, CheckResult> {
  const { prearm, report, off, notBeforeUnixMs: from } = facts
  const failed = new Map<CheckKey, string>()
  let complete = false
  const reportCounts =
    prearm === 'failing' &&
    report !== null &&
    report.atUnixMs >= from &&
    facts.nowUnixMs - report.atUnixMs <= REPORT_VALID_MS
  if (reportCounts) {
    complete = true
    for (const reason of report.reasons) {
      const check = checkOf(reason)
      if (check === null) complete = false
      else if (check !== 'basic' && !failed.has(check)) failed.set(check, reason)
    }
  }
  const allPass = prearm === 'passing' && facts.prearmAtUnixMs >= from
  const hidden = new Set([...failed.keys()].map((key) => HIDES[key]))

  return new Map(
    ARMING_CHECKS.map(({ bit, key }): [CheckKey, CheckResult] => {
      if (off.has(bit)) return [key, { state: 'off' }]
      const reason = failed.get(key)
      if (reason !== undefined) return [key, { state: 'fail', reason }]
      return [key, { state: allPass || (complete && !hidden.has(key)) ? 'pass' : 'unknown' }]
    }),
  )
}
