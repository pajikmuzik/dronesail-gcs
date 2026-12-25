import { describe, expect, it } from 'vitest'
import { CMD, commandsFor, paramsFor, commandDef, placementOf } from './missionCommands'
import {
  History,
  editMission,
  fenceCircle,
  fenceFromShapes,
  fenceShapes,
  fenceVertex,
  homeItem,
  missionPath,
  insertAt,
  makeItem,
  missionStats,
  moveTo,
  removeUids,
  sameItems,
  stripUid,
  withUid,
  type PlanItem,
} from './planModel'
import { distanceM, offsetM } from './geo'

const HOME = { lat: 47.2, lon: 8.6 }
const wp = (north: number, east: number, alt = 30) =>
  withUid(makeItem(CMD.WAYPOINT, offsetM(HOME, north, east), alt, 'relative'))
const jump = (target: number, repeat: number) => {
  const j = withUid(makeItem(CMD.DO_JUMP, null, 0, 'relative'))
  return { ...j, param1: target, param2: repeat }
}

function mission(): PlanItem[] {
  return [withUid(homeItem(HOME, 230)), wp(100, 0), wp(100, 100), jump(1, 1), wp(0, 100)]
}

describe('mission commands', () => {
  it('offers per-family commands and params', () => {
    expect(commandsFor('rover').some((c) => c.id === CMD.TAKEOFF)).toBe(false)
    expect(commandsFor('quad_plane').some((c) => c.id === CMD.VTOL_LAND)).toBe(true)
    const waypoint = commandDef(CMD.WAYPOINT)!
    expect(paramsFor(waypoint, 'copter').map((p) => p.key)).toEqual(['holdTime'])
    expect(paramsFor(waypoint, 'plane').map((p) => p.key)).toEqual(['acceptRadius', 'passRadius'])
  })

  it('places unknown commands by their position', () => {
    expect(placementOf(CMD.RETURN_TO_LAUNCH, 0, 0)).toBe('none')
    expect(placementOf(CMD.TAKEOFF, 0, 0)).toBe('altitude')
    expect(placementOf(31000, 49, 16)).toBe('point')
    expect(placementOf(31000, 0, 0)).toBe('none')
  })

  it('makes items with the command defaults and no stray position', () => {
    const rtl = makeItem(CMD.RETURN_TO_LAUNCH, HOME, 30, 'relative')
    expect(rtl).toMatchObject({ frame: 'mission', lat_deg: 0, lon_deg: 0, alt_m: 0 })
    const takeoff = makeItem(CMD.TAKEOFF, HOME, 25, 'relative')
    expect(takeoff).toMatchObject({ lat_deg: 0, alt_m: 25, param1: 15 })
    const yaw = makeItem(CMD.CONDITION_YAW, null, 0, 'relative')
    expect([yaw.param1, yaw.param2, yaw.param3, yaw.param4]).toEqual([0, 0, 1, 0])
  })
})

describe('editing keeps DO_JUMP targets', () => {
  it('follows its target when items are inserted before it', () => {
    const list = mission()
    const out = insertAt(list, 1, wp(50, 0))
    expect(out[4]!.command).toBe(CMD.DO_JUMP)
    expect(out[4]!.param1).toBe(2)
  })

  it('follows a moved target and survives a deleted one', () => {
    const list = mission()
    const moved = moveTo(list, list[1]!.uid, 4)
    const j = moved.find((i) => i.command === CMD.DO_JUMP)!
    expect(moved[j.param1!]!.uid).toBe(list[1]!.uid)
    const removed = removeUids(list, new Set([list[1]!.uid]))
    const j2 = removed.find((i) => i.command === CMD.DO_JUMP)!
    expect(j2.param1).toBe(1)
    expect(removed[1]!.uid).toBe(list[2]!.uid)
  })

  it('leaves other items untouched', () => {
    const list = mission()
    const out = editMission(list, (l) => l)
    expect(out[1]).toBe(list[1])
  })
})

describe('fence shapes', () => {
  it('splits vertices into polygons by their count and fixes counts on rebuild', () => {
    const a = [0, 1, 2].map((k) => withUid(fenceVertex(true, offsetM(HOME, k * 10, 0), 3)))
    const b = [0, 1, 2, 3].map((k) => withUid(fenceVertex(true, offsetM(HOME, 0, k * 10), 4)))
    const c = withUid(fenceCircle(false, HOME, 30))
    const shapes = fenceShapes([...a, ...b, c])
    expect(shapes.map((s) => s.kind)).toEqual(['polygon', 'polygon', 'circle'])
    const first = shapes[0]!
    if (first.kind !== 'polygon') throw new Error('polygon expected')
    first.items.pop()
    const rebuilt = fenceFromShapes(shapes)
    expect(rebuilt.slice(0, 2).map((v) => v.param1)).toEqual([2, 2])
    expect(rebuilt).toHaveLength(7)
  })
})

describe('mission statistics', () => {
  it('adds the path from home, follows jumps and returns home on RTL', () => {
    const list = [
      withUid(homeItem(HOME, 230)),
      withUid(makeItem(CMD.TAKEOFF, null, 30, 'relative')),
      wp(100, 0),
      wp(100, 100),
      jump(2, 1),
      withUid(makeItem(CMD.RETURN_TO_LAUNCH, null, 0, 'relative')),
      wp(500, 500), // never reached
    ]
    const stats = missionStats(list.map(stripUid), 10)
    // home→A, A→B, B→A (jump), A→B, B→home
    const ab = distanceM(offsetM(HOME, 100, 0), offsetM(HOME, 100, 100))
    const expected = 100 + ab + ab + ab + distanceM(offsetM(HOME, 100, 100), HOME)
    expect(stats.distanceM).toBeCloseTo(expected, 0)
    expect(stats.timeS).toBeCloseTo(expected / 10, 0)
    expect(stats.navItems).toBe(5)
    expect(stats.endless).toBe(false)
  })

  it('adds hold times and has no time without a speed', () => {
    const hold = { ...wp(100, 0), param1: 7 }
    const list = [withUid(homeItem(HOME, 230)), hold].map(stripUid)
    expect(missionStats(list, 10).timeS).toBeCloseTo(100 / 10 + 7, 1)
    expect(missionStats(list, null).timeS).toBeNull()
  })

  it('flags missions that never end', () => {
    const forever = [withUid(homeItem(HOME, 230)), wp(100, 0), jump(1, -1)].map(stripUid)
    expect(missionStats(forever, 10).endless).toBe(true)
    const loiter = [withUid(homeItem(HOME, 230)), withUid(makeItem(CMD.LOITER_UNLIM, HOME, 30, 'relative'))]
    expect(missionStats(loiter.map(stripUid), 10).endless).toBe(true)
  })

  it('leaves the legs of an unknown home out', () => {
    const rtl = withUid(makeItem(CMD.RETURN_TO_LAUNCH, null, 0, 'relative'))
    const list = [withUid(homeItem({ lat: 0, lon: 0 }, 0)), wp(100, 0), wp(100, 100), rtl]
    const ab = distanceM(offsetM(HOME, 100, 0), offsetM(HOME, 100, 100))
    expect(missionStats(list.map(stripUid), 10).distanceM).toBeCloseTo(ab, 1)
  })

  it('draws the line from home and back, but never from an unknown home', () => {
    const rtl = withUid(makeItem(CMD.RETURN_TO_LAUNCH, HOME, 0, 'relative'))
    const [a, b] = [wp(100, 0), wp(100, 100)]
    const home = withUid(homeItem(HOME, 230))
    expect(missionPath([home, a, b, rtl])).toEqual({ path: [home, a, b], back: [b, home] })
    const nowhere = withUid(homeItem({ lat: 0, lon: 0 }, 0))
    expect(missionPath([nowhere, a, b, rtl])).toEqual({ path: [a, b], back: [] })
  })

  it('is empty without a home', () => {
    expect(missionStats([], 10)).toMatchObject({ distanceM: 0, timeS: null, navItems: 0 })
  })
})

describe('history', () => {
  it('undoes and redoes, and a new change clears redo', () => {
    const h = new History<number>(3)
    h.record(1)
    h.record(2)
    expect(h.undo(3)).toBe(2)
    expect(h.redo(2)).toBe(3)
    expect(h.undo(3)).toBe(2)
    h.record(2)
    expect(h.canRedo).toBe(false)
    h.record(5)
    h.record(6)
    h.record(7)
    expect([h.undo(8), h.undo(7), h.undo(6), h.undo(5)]).toEqual([7, 6, 5, null])
  })
})

it('compares items without ids', () => {
  const list = mission()
  expect(
    sameItems(
      list.map(stripUid),
      list.map((i) => ({ ...stripUid(i) })),
    ),
  ).toBe(true)
  expect(sameItems(list.map(stripUid), list.slice(1).map(stripUid))).toBe(false)
})
