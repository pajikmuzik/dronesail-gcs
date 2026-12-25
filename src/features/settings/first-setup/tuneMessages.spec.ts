import { describe, expect, it } from 'vitest'
import type { StatusMessage } from '@/services/gcsApi'
import { tuneMessage } from '@/test/gcsFixtures'
import { readTune } from './tuneMessages'
import recorded from './tuneMessages.sitl.json'

const said = (...texts: string[]): StatusMessage[] => texts.map((text, i) => tuneMessage(text, i + 1))
const state = (...texts: string[]) => readTune(said(...texts), 1)?.state ?? null

const START = 'Tuning: starting tune'
const FLYING = 'Tuning: Must be flying to tune'

describe('readTune', () => {
  it('follows a whole tune, as the script reports it', () => {
    const steps: [string, string, string | null][] = [
      ['Quicktune for multicopter loaded', 'ready', null],
      [START, 'tuning', null],
      ['Starting RLL tune', 'tuning', 'RLL'],
      ['RLL_D 0.0042 sr:1.20', 'tuning', 'RLL'],
      ['adjusting RLL_P 0.135 -> 0.120', 'tuning', 'RLL'],
      ['Tuning: RLL_D done', 'tuning', 'RLL'],
      ['Tuning: RLL done', 'tuning', null],
      ['Starting YAW tune', 'tuning', 'YAW'],
      ['limiting YAW_P 0.900 -> 0.500', 'tuning', 'YAW'],
      ['YAW_P 0.5000', 'tuning', 'YAW'],
      ['Tuning: DONE', 'done', null],
      ['Tuning: saved', 'saved', null],
    ]
    steps.forEach(([, expected, axis], i) => {
      const now = readTune(said(...steps.slice(0, i + 1).map(([text]) => text)), 1)
      expect(now).toMatchObject({ state: expected, axis, at: i + 1 })
    })
  })

  it.each(Object.entries(recorded))(
    'follows what the script of %s said in the simulator: a saved tune, then one put back',
    (_, log) => {
      const all = log.map(([at, text], i) => tuneMessage(String(text), Number(at), { seq: i }))
      const seen = all.map((_, i) => readTune(all.slice(0, i + 1), 1)!)
      const changes = seen
        .map((now) => [now.state, now.axis].filter(Boolean).join(' '))
        .filter((now, i, list) => now !== list[i - 1])
      expect(changes).toEqual([
        ...['tuning', 'tuning RLL', 'tuning', 'tuning RLL', 'tuning PIT', 'tuning', 'tuning PIT'],
        ...['tuning YAW', 'tuning', 'tuning YAW', 'done', 'saved'],
        ...['tuning', 'tuning RLL', 'tuning', 'tuning RLL', 'tuning PIT', 'reverted'],
      ])
    },
  )

  it('knows how a tune ends early', () => {
    expect(state(START, 'Tuning: reverted')).toBe('reverted')
    expect(state(START, 'Tuning: attitude error 12.3deg - ABORTING')).toBe('aborted')
    expect(state(START, 'Internal Error: ./scripts/VTOL-quicktune.lua:12: bad argument')).toBe('error')
    expect(state(START, 'Lua: Error: ./scripts/VTOL-quicktune.lua:12: boom')).toBe('error')
  })

  it('reads a tune also when its first messages were lost', () => {
    expect(state('PIT_P 0.1100 sr:3.10')).toBe('tuning')
  })

  it('keeps a result when the switch stays on "tune" after the landing', () => {
    expect(state(FLYING)).toBe('notFlying')
    expect(state('Tuning: reverted', FLYING)).toBe('reverted')
    expect(state('Tuning: saved', FLYING)).toBe('saved')
    expect(state('Tuning: DONE', FLYING)).toBe('done')
    expect(state('Internal Error: VTOL-quicktune.lua:1: x', FLYING)).toBe('error')
  })

  it('leaves other messages and other vehicles out', () => {
    expect(state('PreArm: Yaw (RC4) is not neutral', 'YAW reset', 'Lua: other.lua:3: boom')).toBeNull()
    expect(state('Tuning: saved', 'Internal Error: param-lockdown.lua:12: boom')).toBe('saved')
    expect(readTune([tuneMessage(START, 1, { system_id: 2 })], 1)).toBeNull()
  })

  it('goes by the time of the last repeat, in whatever order they come', () => {
    const repeated = tuneMessage(START, 9, { first_unix_ms: 1, count: 2 })
    expect(readTune([repeated, tuneMessage('Tuning: reverted', 5)], 1)).toMatchObject({
      state: 'tuning',
      at: 9,
    })
  })
})
