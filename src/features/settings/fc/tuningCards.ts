import { rollPitchTwin } from './rollPitchLock'

/**
 * The controllers of the PID Tuning page, outermost loop last, by the newest
 * parameter names (`paramAliases` finds older ones). `advanced` rows show
 * only with Show advanced.
 */
export interface TuningCard {
  id: 'roll' | 'pitch' | 'yaw' | 'stabilize' | 'altitude' | 'loiter' | 'waypoint' | 'filters'
  /** The rate cards explain themselves. */
  hint: boolean
  basic: readonly string[]
  advanced: readonly string[]
}

const rate = (id: 'roll' | 'pitch' | 'yaw', axis: string): TuningCard => ({
  id,
  hint: false,
  basic: ['P', 'I', 'D'].map((s) => `ATC_RAT_${axis}_${s}`),
  advanced: ['FF', 'D_FF', 'IMAX', 'PDMX', 'SMAX', 'FLTT', 'FLTE', 'FLTD'].map((s) => `ATC_RAT_${axis}_${s}`),
})

export const TUNING_CARDS: readonly TuningCard[] = [
  rate('roll', 'RLL'),
  rate('pitch', 'PIT'),
  rate('yaw', 'YAW'),
  {
    id: 'stabilize',
    hint: true,
    basic: ['ATC_ANG_RLL_P', 'ATC_ANG_PIT_P', 'ATC_ANG_YAW_P', 'ATC_INPUT_TC'],
    advanced: [
      'ATC_ANGLE_MAX',
      'ATC_ACC_R_MAX',
      'ATC_ACC_P_MAX',
      'ATC_ACC_Y_MAX',
      'ATC_RATE_R_MAX',
      'ATC_RATE_P_MAX',
      'ATC_RATE_Y_MAX',
      'ATC_THR_MIX_MAN',
    ],
  },
  {
    id: 'altitude',
    hint: true,
    basic: ['PSC_D_POS_P', 'PSC_D_VEL_P', 'PSC_D_ACC_P', 'PSC_D_ACC_I'],
    advanced: ['PSC_D_ACC_D', 'PSC_D_ACC_FLTE', 'PSC_D_VEL_I', 'PSC_D_JERK', 'MOT_THST_HOVER'],
  },
  {
    id: 'loiter',
    hint: true,
    basic: ['PSC_NE_POS_P', 'PSC_NE_VEL_P', 'PSC_NE_VEL_I', 'PSC_NE_VEL_D', 'LOIT_SPEED_MS'],
    advanced: [
      'LOIT_ACC_MAX_M',
      'LOIT_BRK_ACC_M',
      'LOIT_BRK_JRK_M',
      'LOIT_BRK_DELAY',
      'LOIT_ANG_MAX',
      'PSC_NE_JERK',
    ],
  },
  {
    id: 'waypoint',
    hint: true,
    basic: ['WP_SPD', 'WP_SPD_UP', 'WP_SPD_DN', 'WP_ACC', 'WP_RADIUS_M'],
    advanced: ['WP_ACC_Z', 'WP_ACC_CNR', 'WP_JERK'],
  },
  { id: 'filters', hint: true, basic: ['INS_GYRO_FILTER', 'INS_ACCEL_FILTER'], advanced: [] },
]

/** The roll half of every pair that Lock Roll/Pitch keeps equal. */
export const LOCKED_ROLL_NAMES: readonly string[] = TUNING_CARDS.flatMap((c) => [
  ...c.basic,
  ...c.advanced,
]).filter((name) => /_RLL_|_R_MAX$/.test(name) && rollPitchTwin(name) !== null)
