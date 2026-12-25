/**
 * What an ArduCopter failsafe choice does, as an i18n key under
 * `fc.other.effect`, so each action field can say it in one line. The same
 * action has a different code in each parameter (4.7.1 Copter metadata):
 *
 * | code | BATT_FS_LOW_ACT / _CRT_ACT | FS_THR_ENABLE | FS_GCS_ENABLE |
 * |---|---|---|---|
 * | 0 | warn only | off | off |
 * | 1 | Land | RTL | RTL |
 * | 2 | RTL | removed in 4.0 | removed in 4.0 |
 * | 3 | SmartRTL or RTL | Land | SmartRTL or RTL |
 * | 4 | SmartRTL or Land | SmartRTL or RTL | SmartRTL or Land |
 * | 5 | Terminate | SmartRTL or Land | Land |
 * | 6 | DO_LAND_START or RTL | DO_LAND_START or RTL | DO_LAND_START or RTL |
 * | 7 | Brake or Land | Brake or Land | Brake or Land |
 */
export type FailsafeAction =
  | 'warn'
  | 'off'
  | 'rtl'
  | 'land'
  | 'smartRtlOrRtl'
  | 'smartRtlOrLand'
  | 'terminate'
  | 'landStartOrRtl'
  | 'brakeOrLand'
  | 'removed'

export type FailsafeParam = 'battery' | 'radio' | 'gcs'

const ACTIONS: Record<FailsafeParam, readonly FailsafeAction[]> = {
  battery: [
    'warn',
    'land',
    'rtl',
    'smartRtlOrRtl',
    'smartRtlOrLand',
    'terminate',
    'landStartOrRtl',
    'brakeOrLand',
  ],
  radio: [
    'off',
    'rtl',
    'removed',
    'land',
    'smartRtlOrRtl',
    'smartRtlOrLand',
    'landStartOrRtl',
    'brakeOrLand',
  ],
  gcs: ['off', 'rtl', 'removed', 'smartRtlOrRtl', 'smartRtlOrLand', 'land', 'landStartOrRtl', 'brakeOrLand'],
}

/** The action a failsafe parameter's value selects; `null` for a code this table does not know. */
export function failsafeAction(param: FailsafeParam, value: number): FailsafeAction | null {
  return Number.isInteger(value) ? (ACTIONS[param][value] ?? null) : null
}
