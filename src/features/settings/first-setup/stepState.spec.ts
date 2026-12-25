import { describe, expect, it } from 'vitest'
import en from '@/i18n/en.json'
import { gps, telemetry } from '@/test/gcsFixtures'
import {
  STEP_IDS,
  confirmBasis,
  firstOpen,
  isHelicopter,
  stepsOf,
  stillHolds,
  worst,
  type CheckState,
  type ConfirmId,
  type SetupFacts,
  type StepId,
} from './stepState'
import { NEW_DRONE, READY_DRONE } from './testDrones'

const rc = (patch = {}) => ({
  channels_us: [1500, 1500, 1000, 1500, 1000, 1000, 1000, 1000],
  rssi_pct: 90,
  maybe_old: false,
  age_ms: 0,
  ...patch,
})
const health = (prearm: 'passing' | 'failing' | 'checks_disabled' | null) => ({
  load_pct: 20,
  unhealthy: [],
  sensors: [],
  prearm,
  age_ms: 0,
})
const LIVE = telemetry({ rc: rc(), gps: gps(), health: health('passing') })

function facts(values: Record<string, number>, patch: Partial<SetupFacts> = {}): SetupFacts {
  return {
    param: (name) => values[name] ?? null,
    loaded: true,
    telemetry: LIVE,
    lost: false,
    armed: false,
    rcStale: false,
    gpsStale: false,
    healthStale: false,
    rebootPending: false,
    confirmed: () => false,
    ...patch,
  }
}
const check = (values: Record<string, number>, step: StepId, id: string, patch: Partial<SetupFacts> = {}) =>
  stepsOf(facts(values, patch))
    .find((s) => s.id === step)!
    .checks.find((c) => c.id === id)
const states = (f: SetupFacts) => Object.fromEntries(stepsOf(f).map((s) => [s.id, s.state]))

/** Every situation the tests build; their texts must exist. */
const SITUATIONS: SetupFacts[] = [
  facts(NEW_DRONE),
  facts(READY_DRONE),
  facts(READY_DRONE, { confirmed: () => true }),
  facts(NEW_DRONE, { telemetry: null, lost: true }),
  facts(NEW_DRONE, { telemetry: telemetry({ rc: rc({ maybe_old: true }), gps: gps({ fix: 'no_gps' }) }) }),
  facts(READY_DRONE, {
    armed: true,
    rebootPending: true,
    telemetry: telemetry({ gps: gps({ fix: 'no_fix' }) }),
  }),
  facts(READY_DRONE, { telemetry: telemetry({ health: health('failing') }) }),
  facts(READY_DRONE, { telemetry: telemetry({ health: health('checks_disabled') }) }),
  facts({ ...READY_DRONE, SERIAL3_PROTOCOL: 23, RC9_OPTION: 153, SERVO5_FUNCTION: 33, FS_THR_ENABLE: 1 }),
  facts({
    ...READY_DRONE,
    FLTMODE_CH: 0,
    RC4_OPTION: 31,
    SERVO1_FUNCTION: 0,
    COMPASS_ENABLE: 0,
    GPS1_TYPE: 0,
  }),
  facts({ ...READY_DRONE, FRAME_CLASS: 15, COMPASS_ENABLE: 0, EK3_SRC1_YAW: 0, MOT_PWM_TYPE: 3 }),
  facts({ ...READY_DRONE, CAN_D1_UC_ESC_BM: 15 }),
  ...[8, 99].map((MOT_PWM_TYPE) => facts({ ...READY_DRONE, MOT_PWM_TYPE })),
  facts({ ...READY_DRONE, BRD_IO_ENABLE: 1 }),
  facts({ ...READY_DRONE, BRD_IO_ENABLE: 1, BRD_IO_DSHOT: 0 }),
  facts({ ...READY_DRONE, BRD_IO_ENABLE: 1, BRD_IO_DSHOT: 1, MOT_PWM_TYPE: 7 }),
  facts({ ...READY_DRONE, FS_OPTIONS: 7 }),
  facts({ RC1_OPTION: 0 }),
]

describe('first-setup states', () => {
  it('has a text for every check in every situation', () => {
    const texts = en.firstSetup.check as Record<string, Record<string, string>>
    for (const situation of SITUATIONS)
      for (const step of stepsOf(situation))
        for (const c of step.checks) {
          expect(texts[c.id]?.title, c.id).toBeTruthy()
          expect(texts[c.id]?.[c.reason], `${c.id}.${c.reason}`).toBeTruthy()
        }
  })

  it('claims nothing before the parameters are read', () => {
    expect(new Set(Object.values(states(facts({}, { loaded: false }))))).toEqual(new Set(['unknown']))
  })

  it('shows a new board as open, never as done', () => {
    const s = states(facts(NEW_DRONE))
    expect(Object.values(s)).not.toContain('done')
    // Without a battery monitor there is no battery failsafe yet.
    expect(s).toMatchObject({ frame: 'todo', accel: 'todo', battery: 'todo', failsafes: 'todo' })
    expect(firstOpen(stepsOf(facts(NEW_DRONE)))?.id).toBe('frame')
  })

  it('asks the pilot for what only they can judge, then is done', () => {
    expect(states(facts(READY_DRONE))).toEqual({
      frame: 'check',
      accel: 'check',
      receiver: 'check',
      modes: 'check',
      motors: 'check',
      battery: 'check',
      failsafes: 'done',
      compass: 'done',
      ready: 'check',
      // This drone's firmware has no scripting.
      quicktune: 'absent',
    })
    const all = stepsOf(facts(READY_DRONE, { confirmed: () => true }))
    expect(all.map((s) => s.state)).toEqual(STEP_IDS.map(() => 'done'))
    expect(firstOpen(all)).toBeNull()
  })

  it('leads through QuickTune, and is done once the pilot says the drone is tuned', () => {
    const reason = (id: string, patch: Record<string, number>) =>
      check({ ...READY_DRONE, SCR_ENABLE: 1, ...patch }, 'quicktune', id)?.reason
    expect(reason('script', {})).toBe('todo')
    expect(reason('script', { QUIK_ENABLE: 0 })).toBe('off')
    expect(reason('script', { QUIK_ENABLE: 1 })).toBe('done')
    expect(reason('script', { GPS1_TYPE: 0 })).toBe('noPosition')
    expect(reason('tuneSwitch', {})).toBe('todo')
    expect(reason('tuneSwitch', { RC9_OPTION: 300 })).toBe('done')
    expect(reason('tuneSwitch', { RC9_OPTION: 300, QUIK_OPTIONS: 1, QUIK_AUTO_SAVE: 0 })).toBe('neverSaves')
    expect(reason('loiter', {})).toBe('todo')
    expect(reason('loiter', { FLTMODE3: 5 })).toBe('done')
    const tuned = stepsOf(
      facts({ ...READY_DRONE, SCR_ENABLE: 1 }, { confirmed: (id) => id === 'tuned' }),
    ).find((s) => s.id === 'quicktune')
    expect(tuned?.state).toBe('done')
  })

  it('does not take old radio channels for a working receiver', () => {
    expect(check(READY_DRONE, 'receiver', 'rcInput')?.state).toBe('done')
    expect(check(READY_DRONE, 'receiver', 'rcInput', { rcStale: true })?.state).toBe('todo')
    expect(check(READY_DRONE, 'receiver', 'rcInput', { lost: true })?.state).toBe('unknown')
  })

  it('lets a tricopter need its tail servo', () => {
    const tri = {
      ...READY_DRONE,
      FRAME_CLASS: 7,
      SERVO1_FUNCTION: 33,
      SERVO2_FUNCTION: 34,
      SERVO3_FUNCTION: 0,
      SERVO4_FUNCTION: 36,
    }
    expect(check(tri, 'motors', 'outputs')).toMatchObject({ reason: 'missing', args: { motors: '7' } })
    expect(check({ ...tri, SERVO7_FUNCTION: 39 }, 'motors', 'outputs')?.state).toBe('done')
  })

  it('accepts a coaxial frame once all its motors have an output', () => {
    const x8 = { ...READY_DRONE, FRAME_CLASS: 4 }
    expect(check(x8, 'motors', 'outputs')).toMatchObject({ reason: 'missing' })
    const full = Object.fromEntries(Array.from({ length: 8 }, (_, i) => [`SERVO${i + 1}_FUNCTION`, 33 + i]))
    expect(check({ ...x8, ...full }, 'motors', 'outputs')?.state).toBe('done')
    // Mapping cannot check coaxial frames, but a doubled output is still wrong.
    expect(check({ ...x8, ...full, SERVO9_FUNCTION: 33 }, 'motors', 'outputs')?.reason).toBe('doubled')
  })

  it('takes a missing compass and GPS as an answer', () => {
    const none = { ...READY_DRONE, COMPASS_ENABLE: 0, GPS1_TYPE: 0, EK3_SRC1_YAW: 0 }
    expect(states(facts(none)).compass).toBe('absent')
    expect(check({ ...none, EK3_SRC1_YAW: 1 }, 'compass', 'compass')?.reason).toBe('yawSource')
  })

  it('counts either EKF landing choice, and wants an answer for another action', () => {
    expect(check({ ...READY_DRONE, FS_EKF_ACTION: 3 }, 'failsafes', 'failsafes')?.state).toBe('done')
    expect(check({ ...READY_DRONE, FS_THR_ENABLE: 1 }, 'failsafes', 'failsafes')?.state).toBe('check')
    expect(check({ ...READY_DRONE, FS_THR_ENABLE: 0 }, 'failsafes', 'failsafes')?.state).toBe('todo')
  })

  it('is not done while an option keeps the drone flying', () => {
    for (const [FS_OPTIONS, state] of [
      [0, 'done'],
      [16, 'done'],
      [8, 'done'],
      [1, 'check'],
      [2, 'check'],
      [20, 'check'],
    ] as const)
      expect(check({ ...READY_DRONE, FS_OPTIONS }, 'failsafes', 'failsafes')?.state).toBe(state)
  })

  it('asks for the level again when the orientation changes, whatever trim is stored', () => {
    const basis = confirmBasis('level', new Map(Object.entries(READY_DRONE)))
    const turned = new Map(Object.entries({ ...READY_DRONE, AHRS_ORIENTATION: 4 }))
    expect(stillHolds(basis, confirmBasis('level', turned))).toBe(false)
    expect(check({ ...READY_DRONE, AHRS_ORIENTATION: 4 }, 'accel', 'level')?.state).toBe('check')
  })

  it('is not done without a battery failsafe that can act', () => {
    const rest = Object.fromEntries(Object.entries(READY_DRONE).filter(([n]) => !n.startsWith('BATT_FS_')))
    expect(states(facts({ ...rest, BATT_MONITOR: 0 })).failsafes).toBe('todo')
    expect(check({ ...READY_DRONE, BATT_CRT_VOLT: 0 }, 'failsafes', 'batteryLimit')?.reason).toBe('noLimit')
    // A limit in mAh acts only with a current sensor. Both steps say the same.
    const capacity = { ...READY_DRONE, BATT_CRT_VOLT: 0, BATT_CRT_MAH: 300 }
    expect(check(capacity, 'failsafes', 'batteryLimit')?.state).toBe('todo')
    expect(check(capacity, 'battery', 'voltages')?.state).toBe('todo')
  })

  it('does not take an old pre-arm result for a current one', () => {
    expect(check(READY_DRONE, 'ready', 'prearm')?.state).toBe('done')
    expect(check(READY_DRONE, 'ready', 'prearm', { healthStale: true })?.state).toBe('unknown')
  })

  it('wants the range of every stick', () => {
    expect(check({ ...READY_DRONE, RC3_MIN: 1100, RC3_MAX: 1900 }, 'receiver', 'rcRange')?.state).toBe(
      'check',
    )
  })

  it('knows a helicopter', () => {
    expect([1, 6, 7, 11, 13].filter((c) => isHelicopter(() => c))).toEqual([6, 11, 13])
  })

  it('lets the worst check decide, and "not on this drone" only when all are', () => {
    const of = (...s: CheckState[]) => worst(s.map((state) => ({ id: 'x', state, reason: 'x' })))
    expect(of('done', 'check', 'attention', 'todo')).toBe('attention')
    expect(of('done', 'absent')).toBe('done')
    expect(of('absent', 'absent')).toBe('absent')
    expect(of('unknown', 'done')).toBe('unknown')
  })
})

describe('confirmations', () => {
  const now = (values: Record<string, number>, id: ConfirmId) =>
    confirmBasis(id, new Map(Object.entries(values)))

  it('count only for exactly the values they were given for', () => {
    const given = now(READY_DRONE, 'motors')
    expect(stillHolds(given, now(READY_DRONE, 'motors'))).toBe(true)
    expect(stillHolds(given, now({ ...READY_DRONE, SERVO1_FUNCTION: 34 }, 'motors'))).toBe(false)
    expect(stillHolds(given, now({ ...READY_DRONE, CAN_D1_UC_ESC_BM: 1 }, 'motors'))).toBe(false)
    const can = { ...READY_DRONE, CAN_D1_UC_ESC_OF: 0 }
    expect(stillHolds(now(can, 'motors'), now({ ...can, CAN_D1_UC_ESC_OF: 1 }, 'motors'))).toBe(false)
    const flown = now(READY_DRONE, 'hover')
    expect(stillHolds(flown, now({ ...READY_DRONE, SERVO1_FUNCTION: 34 }, 'hover'))).toBe(false)
    expect(stillHolds(flown, now({ ...READY_DRONE, AHRS_ORIENTATION: 4 }, 'hover'))).toBe(false)
    expect(stillHolds(given, now({ ...READY_DRONE, FS_THR_ENABLE: 0 }, 'motors'))).toBe(true)
  })

  it('never count without a single value', () => {
    expect(stillHolds({}, {})).toBe(false)
  })

  it('survive a trip through JSON as 32-bit floats', () => {
    expect(stillHolds({ A: 0.1 }, { A: Math.fround(0.1) })).toBe(true)
  })
})
