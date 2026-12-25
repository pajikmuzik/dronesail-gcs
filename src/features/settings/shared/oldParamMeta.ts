import type { ParamMeta } from '@/services/paramsApi'
import { paramNames } from './paramAliases'

/**
 * Unit and range of the names that 4.7 replaced, from ArduPilot's 4.6.2
 * Copter metadata. The bundled metadata has only the new names, and most old
 * ones hold centimetres or centidegrees: without this, 5 typed for
 * `WPNAV_SPEED` as m/s would be written as 5 cm/s without a word.
 */
const OLD: Record<string, readonly [units: string | null, min: number, max: number]> = {
  RTL_ALT: ['cm', 30, 300000],
  RTL_ALT_FINAL: ['cm', 0, 1000],
  RTL_SPEED: ['cm/s', 0, 2000],
  ATC_ACCEL_R_MAX: ['cdeg/s/s', 0, 180000],
  ATC_ACCEL_P_MAX: ['cdeg/s/s', 0, 180000],
  ATC_ACCEL_Y_MAX: ['cdeg/s/s', 0, 72000],
  ANGLE_MAX: ['cdeg', 1000, 8000],
  PSC_POSZ_P: [null, 1, 3],
  PSC_VELZ_P: [null, 1, 8],
  PSC_VELZ_I: [null, 0.02, 1],
  PSC_ACCZ_P: [null, 0.2, 1.5],
  PSC_ACCZ_I: [null, 0, 3],
  PSC_ACCZ_D: [null, 0, 0.4],
  PSC_ACCZ_FLTE: ['Hz', 1, 100],
  PSC_JERK_Z: ['m/s/s/s', 5, 50],
  PSC_POSXY_P: [null, 0.5, 2],
  PSC_VELXY_P: [null, 0.1, 6],
  PSC_VELXY_I: [null, 0.02, 1],
  PSC_VELXY_D: [null, 0, 1],
  PSC_JERK_XY: ['m/s/s/s', 1, 20],
  LOIT_SPEED: ['cm/s', 20, 3500],
  LOIT_ACC_MAX: ['cm/s/s', 100, 981],
  LOIT_BRK_ACCEL: ['cm/s/s', 25, 250],
  LOIT_BRK_JERK: ['cm/s/s/s', 500, 5000],
  WPNAV_SPEED: ['cm/s', 10, 2000],
  WPNAV_SPEED_UP: ['cm/s', 10, 1000],
  WPNAV_SPEED_DN: ['cm/s', 10, 500],
  WPNAV_RADIUS: ['cm', 5, 1000],
  WPNAV_ACCEL: ['cm/s/s', 50, 500],
  WPNAV_ACCEL_Z: ['cm/s/s', 50, 500],
  WPNAV_ACCEL_C: ['cm/s/s', 0, 500],
  WPNAV_JERK: ['m/s/s/s', 1, 20],
}

/**
 * Metadata for a replaced name: the new name's label with the old unit and
 * range. Its description is left out, since it speaks of the new unit.
 * Only for a vehicle whose metadata knows the new name.
 */
export function oldParamMeta(
  name: string,
  find: (name: string) => ParamMeta | undefined,
): ParamMeta | undefined {
  const old = OLD[name]
  const renamed = old && find(paramNames(name)[0] ?? name)
  if (!old || !renamed) return undefined
  const [units, min, max] = old
  return {
    ...renamed,
    name,
    description: '',
    units,
    unit_text: units,
    min,
    max,
    increment: null,
  }
}
