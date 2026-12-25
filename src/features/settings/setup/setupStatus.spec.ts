import { describe, expect, it } from 'vitest'
import type { StatusMessage } from '@/services/gcsApi'
import {
  PREARM_BURST_MS,
  channelRoles,
  latestPrearmReport,
  modeParams,
  modeSwitchPosition,
  modeSwitchRange,
} from './setupStatus'

let seq = 0
function msg(text: string, atUnixMs: number, systemId = 1): StatusMessage {
  seq += 1
  return {
    seq,
    system_id: systemId,
    component_id: 1,
    severity: 'critical',
    text,
    count: 1,
    first_unix_ms: atUnixMs,
    last_unix_ms: atUnixMs,
    vehicle_boot_ms: null,
  }
}

describe('latestPrearmReport', () => {
  it('returns nothing when the vehicle sent no PreArm text', () => {
    expect(latestPrearmReport([msg('EKF3 IMU0 is using GPS', 1000)], 1)).toBeNull()
  })

  it('keeps only the newest burst, in arrival order, without the prefix', () => {
    const t0 = 100_000
    const report = latestPrearmReport(
      [
        msg('PreArm: Compass not calibrated', t0 - 30_000),
        msg('PreArm: GPS 1: Bad fix', t0 + 200),
        msg('PreArm: Throttle below failsafe', t0),
        msg('PreArm: Other vehicle', t0 + 300, 2),
        msg('Mode change to LOITER', t0 + 100),
      ],
      1,
    )
    expect(report).toEqual({
      atUnixMs: t0 + 200,
      reasons: ['Throttle below failsafe', 'GPS 1: Bad fix'],
    })
  })

  it('treats texts within the burst window as one report', () => {
    const t0 = 50_000
    const report = latestPrearmReport(
      [
        msg('PreArm: A', t0 - PREARM_BURST_MS),
        msg('PreArm: B', t0 - PREARM_BURST_MS - 1),
        msg('PreArm: C', t0),
      ],
      1,
    )
    expect(report?.reasons).toEqual(['A', 'C'])
  })

  it('picks up a repeat whose time moved on', () => {
    const repeated = { ...msg('PreArm: Compass not calibrated', 1000), count: 2, last_unix_ms: 61_000 }
    expect(latestPrearmReport([repeated, msg('PreArm: Old', 2000)], 1)?.reasons).toEqual([
      'Compass not calibrated',
    ])
  })
})

describe('mode switch', () => {
  it('decodes positions like ArduPilot read_6pos_switch', () => {
    expect(
      [1000, 1230, 1231, 1360, 1361, 1490, 1491, 1620, 1621, 1749, 1750, 2000].map(modeSwitchPosition),
    ).toEqual([0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5])
  })

  it('ignores pulses ArduPilot treats as invalid', () => {
    expect(modeSwitchPosition(800)).toBeNull()
    expect(modeSwitchPosition(2200)).toBeNull()
    expect(modeSwitchPosition(null)).toBeNull()
  })

  it('gives each position its range', () => {
    expect(modeSwitchRange(0)).toEqual([null, 1230])
    expect(modeSwitchRange(2)).toEqual([1361, 1490])
    expect(modeSwitchRange(5)).toEqual([1750, null])
  })

  it('names the mode parameters per vehicle family', () => {
    expect(modeParams('copter')?.channel).toBe('FLTMODE_CH')
    expect(modeParams('quad_plane')?.slots[5]).toBe('FLTMODE6')
    expect(modeParams('rover')).toEqual({
      channel: 'MODE_CH',
      slots: ['MODE1', 'MODE2', 'MODE3', 'MODE4', 'MODE5', 'MODE6'],
    })
    expect(modeParams('sub')).toBeNull()
  })
})

describe('channelRoles', () => {
  it('reads roles from the vehicle parameters only', () => {
    const params: Record<string, number> = {
      RCMAP_ROLL: 1,
      RCMAP_PITCH: 2,
      RCMAP_THROTTLE: 3,
      RCMAP_YAW: 4,
      FLTMODE_CH: 5,
    }
    const roles = channelRoles((name) => params[name] ?? null, 'copter')
    expect([...roles.entries()]).toEqual([
      [1, ['roll']],
      [2, ['pitch']],
      [3, ['throttle']],
      [4, ['yaw']],
      [5, ['mode']],
    ])
  })

  it('guesses nothing without parameters and skips a disabled mode channel', () => {
    expect(channelRoles(() => null, 'copter').size).toBe(0)
    const roles = channelRoles(
      (name) => (name === 'MODE_CH' ? 0 : name === 'RCMAP_THROTTLE' ? 3 : null),
      'rover',
    )
    expect([...roles.entries()]).toEqual([[3, ['throttle']]])
  })
})
