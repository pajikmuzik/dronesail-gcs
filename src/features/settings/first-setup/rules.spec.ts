import { positionOnChannel } from './switches'
import { describe, expect, it } from 'vitest'
import { escKind, escValues, ioDshotProblem, outputMask } from './esc'
import { gcsEffect, landValues, radioEffect } from './failsafes'
import { canHoldPosition, neverSaves, otherFunctions, switchEffect, tuneSwitchValues } from './quicktune'
import { ELRS_420K, mayBeOwnLink, receiverValues } from './receivers'
import { auxConflicts, movedChannel, switchPosition, switchValues } from './switches'

const of =
  (values: Record<string, number>) =>
  (name: string): number | null =>
    values[name] ?? null
/** Motors 1–4 on outputs 1–4. */
const QUAD = { SERVO1_FUNCTION: 33, SERVO2_FUNCTION: 34, SERVO3_FUNCTION: 35, SERVO4_FUNCTION: 36 }

describe('ESC kinds', () => {
  it('reads the kind from the signal type', () => {
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 6 }))).toBe('dshot')
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 0 }))).toBe('pwm')
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 3 }))).toBe('brushed')
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 8 }))).toBe('range')
    expect(escKind(of({}))).toBeNull()
  })

  it('is CAN only when every motor output goes out over CAN', () => {
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 0, CAN_D1_UC_ESC_BM: 0b1111 }))).toBe('can')
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 0, CAN_D1_UC_ESC_BM: 0b0111 }))).toBe('pwm')
    expect(escKind(of({ ...QUAD, MOT_PWM_TYPE: 0, CAN_D1_UC_ESC_BM: 3, CAN_D2_UC_ESC_BM: 12 }))).toBe('can')
  })

  it('covers all 16 outputs in the CAN mask', () => {
    expect(outputMask([1, 2, 3, 4])).toBe(15)
    expect(outputMask([9, 16])).toBe(256 + 32768)
  })

  it('knows when DShot cannot get through an IO processor', () => {
    const io = { ...QUAD, MOT_PWM_TYPE: 6, BRD_IO_ENABLE: 1 }
    expect(ioDshotProblem(of({ ...QUAD, MOT_PWM_TYPE: 6 }))).toBeNull()
    expect(ioDshotProblem(of(io))).toBe('unsupported')
    expect(ioDshotProblem(of({ ...io, BRD_IO_DSHOT: 0 }))).toBe('off')
    expect(ioDshotProblem(of({ ...io, BRD_IO_DSHOT: 1 }))).toBeNull()
    expect(ioDshotProblem(of({ ...io, BRD_IO_DSHOT: 1, MOT_PWM_TYPE: 7 }))).toBe('rate')
    // Motors on AUX (9 and up) do not pass through it.
    expect(ioDshotProblem(of({ SERVO9_FUNCTION: 33, MOT_PWM_TYPE: 6, BRD_IO_ENABLE: 1 }))).toBeNull()
  })

  it('proposes what each kind needs, and leaves CAN when changing away from it', () => {
    expect(escValues('dshot', 6, of(QUAD))).toEqual([
      { name: 'MOT_PWM_TYPE', value: 6 },
      { name: 'SERVO_BLH_AUTO', value: 1 },
    ])
    expect(escValues('dshot', 6, of({ ...QUAD, BRD_IO_ENABLE: 1, BRD_IO_DSHOT: 0 }))).toContainEqual({
      name: 'BRD_IO_DSHOT',
      value: 1,
    })
    expect(escValues('can', 0, of(QUAD))).toEqual([
      { name: 'CAN_P1_DRIVER', value: 1 },
      { name: 'CAN_D1_PROTOCOL', value: 1 },
      { name: 'CAN_D1_UC_ESC_BM', value: 15 },
    ])
    expect(escValues('pwm', 0, of({ ...QUAD, CAN_D1_UC_ESC_BM: 15 }))).toContainEqual({
      name: 'CAN_D1_UC_ESC_BM',
      value: 0,
    })
  })

  it('leaves the tail servo of a tricopter out', () => {
    const tri = {
      FRAME_CLASS: 7,
      SERVO9_FUNCTION: 33,
      SERVO10_FUNCTION: 34,
      SERVO12_FUNCTION: 36,
      SERVO1_FUNCTION: 39,
    }
    const mask = outputMask([9, 10, 12])
    expect(escKind(of({ ...tri, CAN_D1_UC_ESC_BM: mask }))).toBe('can')
    expect(escValues('can', 0, of(tri))).toContainEqual({ name: 'CAN_D1_UC_ESC_BM', value: mask })
    expect(ioDshotProblem(of({ ...tri, MOT_PWM_TYPE: 6, BRD_IO_ENABLE: 1 }))).toBeNull()
  })

  it('never proposes an ESC calibration', () => {
    for (const kind of ['dshot', 'pwm', 'can'] as const)
      expect(escValues(kind, 0, of(QUAD)).map((v) => v.name)).not.toContain('ESC_CALIBRATION')
  })
})

describe('receivers', () => {
  const PORTS = { SERIAL0_PROTOCOL: 2, SERIAL1_PROTOCOL: 2, SERIAL2_PROTOCOL: 23, SERIAL3_PROTOCOL: -1 }

  it('sets ELRS in MAVLink mode as on the drone we tested with', () => {
    expect(receiverValues('elrs_mavlink', 1, false, of(PORTS))).toEqual([
      { name: 'SERIAL1_PROTOCOL', value: 2 },
      { name: 'SERIAL1_BAUD', value: 460 },
      { name: 'RSSI_TYPE', value: 5 },
    ])
  })

  it('frees the other receiver port and keeps the other RC options', () => {
    expect(receiverValues('crsf', 3, true, of({ ...PORTS, RC_OPTIONS: 32 }))).toEqual([
      { name: 'SERIAL2_PROTOCOL', value: -1 },
      { name: 'SERIAL3_PROTOCOL', value: 23 },
      { name: 'RSSI_TYPE', value: 3 },
      { name: 'RC_OPTIONS', value: 32 | ELRS_420K },
    ])
  })

  it('writes nothing for the RC input pin and warns about a MAVLink port', () => {
    expect(receiverValues('pin', 1, false, of(PORTS))).toEqual([])
    expect(mayBeOwnLink(of(PORTS), 1)).toBe(true)
    expect(mayBeOwnLink(of(PORTS), 2)).toBe(false)
  })
})

describe('switches', () => {
  const RC = { RCMAP_ROLL: 1, RCMAP_PITCH: 2, RCMAP_THROTTLE: 3, RCMAP_YAW: 4, FLTMODE_CH: 5 }

  it('finds the switch that moved, never a stick or the mode switch', () => {
    const before = [1500, 1500, 1000, 1500, 1000, 1000, 1000]
    const reserved = new Set([1, 2, 3, 4, 5])
    expect(movedChannel(before, [2000, 1500, 1000, 1500, 2000, 1000, 1020], reserved)).toBeNull()
    expect(movedChannel(before, [2000, 1500, 1000, 1500, 1000, 1000, 2000], reserved)).toBe(7)
    // A channel that loses its signal did not move.
    expect(movedChannel(before, [1500, 1500, 1000, 1500, 1000, 0, 1000], reserved)).toBeNull()
  })

  it('reads the position as ArduPilot does', () => {
    expect([1000, 1199, 1200, 1500, 1800, 1801].map(switchPosition)).toEqual([
      'low',
      'low',
      'middle',
      'middle',
      'middle',
      'high',
    ])
    expect(switchPosition(0)).toBeNull()
  })

  it('moves a function instead of doubling it', () => {
    expect(switchValues({ arm: 7, estop: 8 }, of({ ...RC, RC6_OPTION: 153, RC9_OPTION: 31 }))).toEqual([
      { name: 'RC6_OPTION', value: 0 },
      { name: 'RC7_OPTION', value: 153 },
      { name: 'RC8_OPTION', value: 31 },
      { name: 'RC9_OPTION', value: 0 },
    ])
  })

  it('uses the combined function for one switch', () => {
    expect(switchValues({ arm: 7, estop: 7 }, of(RC))).toEqual([{ name: 'RC7_OPTION', value: 165 }])
    // Only the stop moves away: the combined switch keeps arming.
    expect(switchValues({ arm: null, estop: 8 }, of({ ...RC, RC7_OPTION: 165 }))).toEqual([
      { name: 'RC7_OPTION', value: 153 },
      { name: 'RC8_OPTION', value: 31 },
    ])
    // Only arming moves away: the combined switch keeps stopping.
    expect(switchValues({ arm: 8, estop: null }, of({ ...RC, RC7_OPTION: 165 }))).toEqual([
      { name: 'RC7_OPTION', value: 31 },
      { name: 'RC8_OPTION', value: 153 },
    ])
    // Picking the other role on the same channel makes it a combined switch.
    expect(switchValues({ arm: null, estop: 7 }, of({ ...RC, RC7_OPTION: 153 }))).toEqual([
      { name: 'RC7_OPTION', value: 165 },
    ])
    expect(switchValues({ arm: 7, estop: null }, of({ ...RC, RC7_OPTION: 31 }))).toEqual([
      { name: 'RC7_OPTION', value: 165 },
    ])
  })

  it('names what ArduPilot will not arm with', () => {
    expect(auxConflicts(of({ ...RC, RC7_OPTION: 153, RC8_OPTION: 31 }))).toEqual([])
    expect(auxConflicts(of({ ...RC, RC7_OPTION: 153, RC8_OPTION: 153 }))).toEqual([
      { kind: 'duplicate', channels: [7, 8] },
    ])
    expect(auxConflicts(of({ ...RC, RC5_OPTION: 31 }))).toEqual([{ kind: 'reserved', channels: [5] }])
  })
})

describe('failsafes', () => {
  it('lands on every one, and keeps a stricter EKF choice', () => {
    expect(landValues(of({}))).toEqual([
      { name: 'FS_THR_ENABLE', value: 3 },
      { name: 'FS_GCS_ENABLE', value: 5 },
      { name: 'BATT_FS_LOW_ACT', value: 1 },
      { name: 'BATT_FS_CRT_ACT', value: 1 },
      { name: 'FS_EKF_ACTION', value: 1 },
    ])
    expect(landValues(of({ FS_EKF_ACTION: 3 }))).toContainEqual({ name: 'FS_EKF_ACTION', value: 3 })
  })

  it('clears first what makes the drone fly on, and keeps every other option', () => {
    const offered = (FS_OPTIONS: number) =>
      landValues(of({ FS_OPTIONS })).find((v) => v.name === 'FS_OPTIONS')?.value
    expect([23, 7, 63, 20, 1].map(offered)).toEqual([16, 0, 56, 16, 0])
    expect([16, 24, 8, 0].map(offered)).toEqual([0, 8, 8, 0])
  })

  it('says in which modes the drone flies on', () => {
    expect([0, 1, 4, 5, null].map(radioEffect)).toEqual([
      'radio',
      'radioNotAuto',
      'radioNotGuided',
      'radioNotAutoGuided',
      'radio',
    ])
    expect([0, 16, 2, 18, null].map(gcsEffect)).toEqual([
      'gcsAlways',
      'gcsAuto',
      'gcsNotAuto',
      'gcsRarely',
      'gcsAuto',
    ])
  })
})

describe('QuickTune', () => {
  it('needs a GPS and a heading', () => {
    expect(canHoldPosition(of({ GPS1_TYPE: 1, COMPASS_ENABLE: 1 }))).toBe(true)
    expect(canHoldPosition(of({ GPS1_TYPE: 0, COMPASS_ENABLE: 1 }))).toBe(false)
    expect(canHoldPosition(of({ GPS1_TYPE: 1, COMPASS_ENABLE: 0, EK3_SRC1_YAW: 0 }))).toBe(false)
    expect(canHoldPosition(of({ GPS1_TYPE: 1, COMPASS_ENABLE: 0, EK3_SRC1_YAW: 8 }))).toBe(true)
  })

  it('moves the switch, and gives a two-position one a time to save', () => {
    const now = of({ RC9_OPTION: 300, QUIK_OPTIONS: 2, QUIK_AUTO_SAVE: 0 })
    expect(tuneSwitchValues(10, 'three', now)).toEqual([
      { name: 'RC9_OPTION', value: 0 },
      { name: 'RC10_OPTION', value: 300 },
      { name: 'QUIK_OPTIONS', value: 2 },
    ])
    expect(tuneSwitchValues(9, 'two', now)).toEqual([
      { name: 'RC9_OPTION', value: 300 },
      { name: 'QUIK_OPTIONS', value: 3 },
      { name: 'QUIK_AUTO_SAVE', value: 10 },
    ])
    expect(tuneSwitchValues(9, 'two', of({ QUIK_AUTO_SAVE: 30 }))).not.toContainEqual(
      expect.objectContaining({ name: 'QUIK_AUTO_SAVE' }),
    )
    // Left from a two-position switch, it would save without the pilot.
    expect(tuneSwitchValues(9, 'three', of({ QUIK_AUTO_SAVE: 10 }))).toContainEqual({
      name: 'QUIK_AUTO_SAVE',
      value: 0,
    })
    expect(switchEffect('three', 'middle', of({ QUIK_AUTO_SAVE: 10 }))).toBe('tuneAndSave')
    expect(neverSaves(of({ QUIK_OPTIONS: 1, QUIK_AUTO_SAVE: 0 }))).toBe(true)
  })

  it('knows what each position does, and leaves switches with another function alone', () => {
    expect((['low', 'middle', 'high'] as const).map((at) => switchEffect('three', at, of({})))).toEqual([
      'revert',
      'tune',
      'save',
    ])
    expect(
      (['low', 'middle', 'high'] as const).map((at) => switchEffect('two', at, of({ QUIK_AUTO_SAVE: 10 }))),
    ).toEqual(['revert', 'nothing', 'tuneAndSave'])
    expect(otherFunctions(of({ RC7_OPTION: 153, RC9_OPTION: 300 }))).toEqual([7])
  })

  it('reads a reversed switch as ArduPilot does', () => {
    expect(positionOnChannel(9, 1000, of({ RC9_REVERSED: 1, RC_OPTIONS: 128 }))).toBe('high')
    expect(positionOnChannel(9, 1500, of({ RC9_REVERSED: 1, RC_OPTIONS: 128 }))).toBe('middle')
    expect(positionOnChannel(9, 1000, of({ RC9_REVERSED: 1, RC_OPTIONS: 32 }))).toBe('low')
  })
})
