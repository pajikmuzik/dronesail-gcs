import { FrameClass } from '../fc/frameGeometry'
import { outputsOfMotors } from '../fc/motorLayout'
import type { WantedValue } from '../shared/reviewValues'

/** Which kind of ESC the vehicle is set up for, and what each kind needs (ADR 0029). */
type ParamOf = (name: string) => number | null

/** `MOT_PWM_TYPE` (`AP_Motors::pwm_type`). */
export const PwmType = {
  Normal: 0,
  OneShot: 1,
  OneShot125: 2,
  Brushed: 3,
  DShot150: 4,
  DShot300: 5,
  DShot600: 6,
  DShot1200: 7,
  PwmRange: 8,
  PwmAngle: 9,
} as const
export const DSHOT_TYPES: readonly number[] = [
  PwmType.DShot150,
  PwmType.DShot300,
  PwmType.DShot600,
  PwmType.DShot1200,
]
/** Types whose ESCs must learn the throttle range. */
export const PWM_TYPES: readonly number[] = [PwmType.Normal, PwmType.OneShot, PwmType.OneShot125]

export type EscKind = 'dshot' | 'pwm' | 'can' | 'brushed' | 'range'

/** A tricopter's "Motor 7" is its tail servo (`AP_MotorsTri`): no ESC. */
const TRI_TAIL_SERVO = 7

/** The outputs that drive an ESC, 1-based. */
export const motorOutputs = (param: ParamOf): number[] =>
  [...outputsOfMotors(param)]
    .filter(([motor]) => param('FRAME_CLASS') !== FrameClass.Tri || motor !== TRI_TAIL_SERVO)
    .flatMap(([, outputs]) => outputs)
    .sort((a, b) => a - b)

/** Bit n is output n + 1 (`CAN_D1_UC_ESC_BM`). */
export const outputMask = (outputs: readonly number[]) =>
  outputs.reduce((mask, output) => mask + 2 ** (output - 1), 0)

/** All motor outputs go out over DroneCAN, on the first or the second driver. */
function motorsOnCan(param: ParamOf): boolean {
  const motors = motorOutputs(param)
  if (motors.length === 0) return false
  const mask = (param('CAN_D1_UC_ESC_BM') ?? 0) | (param('CAN_D2_UC_ESC_BM') ?? 0)
  return motors.every((output) => (mask & (1 << (output - 1))) !== 0)
}

export function escKind(param: ParamOf): EscKind | null {
  if (motorsOnCan(param)) return 'can'
  const type = param('MOT_PWM_TYPE')
  if (type === null) return null
  if (DSHOT_TYPES.includes(type)) return 'dshot'
  if (PWM_TYPES.includes(type)) return 'pwm'
  if (type === PwmType.Brushed) return 'brushed'
  return type === PwmType.PwmRange || type === PwmType.PwmAngle ? 'range' : null
}

/** An IO processor drives outputs 1 to 8 ("MAIN"); boards without one have no `BRD_IO_ENABLE`. */
const IO_OUTPUTS = 8
export const usesIoOutputs = (param: ParamOf) =>
  (param('BRD_IO_ENABLE') ?? 0) !== 0 && motorOutputs(param).some((output) => output <= IO_OUTPUTS)

/**
 * Why DShot can't reach the motors through the IO processor: its DShot
 * firmware doesn't exist for this board, isn't turned on, or the rate is
 * too high for it. ArduPilot itself gives no pre-arm message.
 */
export function ioDshotProblem(
  param: ParamOf,
  type = param('MOT_PWM_TYPE'),
): 'unsupported' | 'off' | 'rate' | null {
  if (type === null || !DSHOT_TYPES.includes(type) || !usesIoOutputs(param)) return null
  const dshot = param('BRD_IO_DSHOT')
  if (dshot === null) return 'unsupported'
  if (dshot !== 1) return 'off'
  return type === PwmType.DShot1200 ? 'rate' : null
}

/** `CAN_P1_DRIVER`: first driver; `CAN_D1_PROTOCOL`: DroneCAN. */
const FIRST_DRIVER = 1
const DRONECAN = 1

/** What to write for a kind of ESC. `type` is the chosen `MOT_PWM_TYPE`; CAN ignores it. */
export function escValues(kind: 'dshot' | 'pwm' | 'can', type: number, param: ParamOf): WantedValue[] {
  if (kind === 'can')
    return [
      { name: 'CAN_P1_DRIVER', value: FIRST_DRIVER },
      { name: 'CAN_D1_PROTOCOL', value: DRONECAN },
      { name: 'CAN_D1_UC_ESC_BM', value: outputMask(motorOutputs(param)) },
    ]
  const wanted: WantedValue[] = [{ name: 'MOT_PWM_TYPE', value: type }]
  if (kind === 'dshot') {
    // Pass-through and DShot commands for all motors.
    wanted.push({ name: 'SERVO_BLH_AUTO', value: 1 })
    if (usesIoOutputs(param) && param('BRD_IO_DSHOT') !== null)
      wanted.push({ name: 'BRD_IO_DSHOT', value: 1 })
  }
  for (const name of ['CAN_D1_UC_ESC_BM', 'CAN_D2_UC_ESC_BM'])
    if ((param(name) ?? 0) !== 0) wanted.push({ name, value: 0 })
  return wanted
}
