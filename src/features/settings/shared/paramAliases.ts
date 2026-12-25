/**
 * Parameters that ArduPilot renamed, newest name first. A page asks for the
 * first name the vehicle actually has, so one page works across firmware
 * versions; if the vehicle has none of them the field is hidden, never
 * guessed. Names checked against the bundled 4.7.1 Copter metadata.
 *
 * Started in M4.R1 for the GPS page; M4.R2 added RTL, M4.R6 the attitude,
 * position and waypoint controllers.
 */
const ALIASES: readonly (readonly string[])[] = [
  ['GPS1_TYPE', 'GPS_TYPE'],
  ['GPS2_TYPE', 'GPS_TYPE2'],
  ['GPS1_RATE_MS', 'GPS_RATE_MS'],
  ['GPS2_RATE_MS', 'GPS_RATE_MS2'],
  ['GPS1_DELAY_MS', 'GPS_DELAY_MS'],
  ['GPS2_DELAY_MS', 'GPS_DELAY_MS2'],
  ['GPS1_POS_X', 'GPS_POS1_X'],
  ['GPS1_POS_Y', 'GPS_POS1_Y'],
  ['GPS1_POS_Z', 'GPS_POS1_Z'],
  ['GPS2_POS_X', 'GPS_POS2_X'],
  ['GPS2_POS_Y', 'GPS_POS2_Y'],
  ['GPS2_POS_Z', 'GPS_POS2_Z'],
  ['GPS1_GNSS_MODE', 'GPS_GNSS_MODE'],
  ['GPS2_GNSS_MODE', 'GPS_GNSS_MODE2'],
  // 4.7 moved RTL to SI units: the old names hold centimetres (per second),
  // so each name is shown with its own metadata and unit, never converted.
  ['RTL_ALT_M', 'RTL_ALT'],
  ['RTL_ALT_FINAL_M', 'RTL_ALT_FINAL'],
  ['RTL_SPEED_MS', 'RTL_SPEED'],
  // 4.7 renamed the tuning parameters too (`convert_parameters` in
  // AC_AttitudeControl, AC_PosControl, AC_WPNav and AC_Loiter). Many old ones
  // hold centimetres or centidegrees, and PSC_ACCZ_P/I/D ten times the new value.
  ['ATC_ACC_R_MAX', 'ATC_ACCEL_R_MAX'],
  ['ATC_ACC_P_MAX', 'ATC_ACCEL_P_MAX'],
  ['ATC_ACC_Y_MAX', 'ATC_ACCEL_Y_MAX'],
  ['ATC_ANGLE_MAX', 'ANGLE_MAX'],
  ['PSC_D_POS_P', 'PSC_POSZ_P'],
  ['PSC_D_VEL_P', 'PSC_VELZ_P'],
  ['PSC_D_VEL_I', 'PSC_VELZ_I'],
  ['PSC_D_ACC_P', 'PSC_ACCZ_P'],
  ['PSC_D_ACC_I', 'PSC_ACCZ_I'],
  ['PSC_D_ACC_D', 'PSC_ACCZ_D'],
  ['PSC_D_ACC_FLTE', 'PSC_ACCZ_FLTE'],
  ['PSC_D_JERK', 'PSC_JERK_Z'],
  ['PSC_NE_POS_P', 'PSC_POSXY_P'],
  ['PSC_NE_VEL_P', 'PSC_VELXY_P'],
  ['PSC_NE_VEL_I', 'PSC_VELXY_I'],
  ['PSC_NE_VEL_D', 'PSC_VELXY_D'],
  ['PSC_NE_JERK', 'PSC_JERK_XY'],
  ['LOIT_SPEED_MS', 'LOIT_SPEED'],
  ['LOIT_ACC_MAX_M', 'LOIT_ACC_MAX'],
  ['LOIT_BRK_ACC_M', 'LOIT_BRK_ACCEL'],
  ['LOIT_BRK_JRK_M', 'LOIT_BRK_JERK'],
  ['WP_SPD', 'WPNAV_SPEED'],
  ['WP_SPD_UP', 'WPNAV_SPEED_UP'],
  ['WP_SPD_DN', 'WPNAV_SPEED_DN'],
  ['WP_RADIUS_M', 'WPNAV_RADIUS'],
  ['WP_ACC', 'WPNAV_ACCEL'],
  ['WP_ACC_Z', 'WPNAV_ACCEL_Z'],
  ['WP_ACC_CNR', 'WPNAV_ACCEL_C'],
  ['WP_JERK', 'WPNAV_JERK'],
]

const BY_NAME = new Map<string, readonly string[]>(ALIASES.flatMap((names) => names.map((n) => [n, names])))

/** Every name of a parameter, newest first (just the name when it was never renamed). */
export function paramNames(name: string): readonly string[] {
  return BY_NAME.get(name) ?? [name]
}

/** The name this vehicle uses for a parameter; `null` when it has none of them. */
export function resolveParam(name: string, has: (name: string) => boolean): string | null {
  return paramNames(name).find(has) ?? null
}
