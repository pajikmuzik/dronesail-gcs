import type { MissionFrame, MissionItem, MissionType } from '@/services/gcsApi'
import { CMD, commandDef, isNav, placementOf, type CommandDef } from './missionCommands'
import { distanceM, type LatLon } from './geo'

/**
 * The plan being edited: the mission (home first), the fence and the rally
 * points. Pure functions only; the Pinia store holds the state and history.
 */

/** A list item with a stable id for the list, the map and selection. */
export interface PlanItem extends MissionItem {
  uid: number
}

export interface PlanDoc {
  mission: PlanItem[]
  fence: PlanItem[]
  rally: PlanItem[]
}

let nextUid = 1

export function withUid(item: MissionItem): PlanItem {
  return { ...item, uid: nextUid++ }
}

/** The plain item, as sent to the vehicle or written to a file. */
export function stripUid(item: PlanItem): MissionItem {
  const plain: Partial<PlanItem> = { ...item }
  delete plain.uid
  return plain as MissionItem
}

export function emptyDoc(): PlanDoc {
  return { mission: [], fence: [], rally: [] }
}

export function listOf(doc: PlanDoc, type: MissionType): PlanItem[] {
  return doc[type]
}

export function withList(doc: PlanDoc, type: MissionType, list: PlanItem[]): PlanDoc {
  return { ...doc, [type]: list }
}

/** A plain item at a place. `at` is ignored for items without a position. */
export function makeItem(
  command: number,
  at: LatLon | null,
  altM: number,
  frame: MissionFrame,
  def: CommandDef | undefined = commandDef(command),
): MissionItem {
  const params: (number | null)[] = [0, 0, 0, 0]
  for (const p of def?.params ?? []) params[p.param - 1] = p.initial
  const placement = def?.placement ?? 'point'
  return {
    command,
    frame: placement === 'none' ? 'mission' : frame,
    param1: params[0] ?? null,
    param2: params[1] ?? null,
    param3: params[2] ?? null,
    param4: params[3] ?? null,
    lat_deg: placement === 'point' && at ? at.lat : 0,
    lon_deg: placement === 'point' && at ? at.lon : 0,
    alt_m: placement === 'none' ? 0 : altM,
    autocontinue: true,
  }
}

/** The planned home item (seq 0). ArduPilot uses its own home; this one only anchors the plan. */
export function homeItem(at: LatLon, altMslM: number): MissionItem {
  return {
    command: CMD.WAYPOINT,
    frame: 'amsl',
    param1: 0,
    param2: 0,
    param3: 0,
    param4: 0,
    lat_deg: at.lat,
    lon_deg: at.lon,
    alt_m: altMslM,
    autocontinue: true,
  }
}

/**
 * Applies an edit to the mission and keeps every `DO_JUMP` pointing at the
 * same item: targets are resolved to item ids before the edit and back to
 * sequence numbers after it. A jump whose target was deleted points at the
 * item that took its place (or the last item).
 */
export function editMission(list: PlanItem[], edit: (list: PlanItem[]) => PlanItem[]): PlanItem[] {
  const targets = new Map<number, number>()
  for (const item of list) {
    if (item.command !== CMD.DO_JUMP || item.param1 === null) continue
    const target = list[Math.round(item.param1)]
    if (target) targets.set(item.uid, target.uid)
  }
  const oldIndex = new Map(list.map((item, i) => [item.uid, i]))
  const edited = edit([...list])
  const newIndex = new Map(edited.map((item, i) => [item.uid, i]))
  return edited.map((item) => {
    const targetUid = targets.get(item.uid)
    if (targetUid === undefined) return item
    let seq = newIndex.get(targetUid)
    if (seq === undefined) {
      // The target is gone: the item now at its old place, if any.
      const was = oldIndex.get(targetUid) ?? 1
      seq = Math.max(1, Math.min(was, edited.length - 1))
    }
    return seq === item.param1 ? item : { ...item, param1: seq }
  })
}

export function insertAt(list: PlanItem[], index: number, item: PlanItem): PlanItem[] {
  return editMission(list, (l) => {
    l.splice(index, 0, item)
    return l
  })
}

export function removeUids(list: PlanItem[], uids: ReadonlySet<number>): PlanItem[] {
  return editMission(list, (l) => l.filter((i) => !uids.has(i.uid)))
}

export function moveTo(list: PlanItem[], uid: number, index: number): PlanItem[] {
  return editMission(list, (l) => {
    const from = l.findIndex((i) => i.uid === uid)
    if (from < 0) return l
    const [item] = l.splice(from, 1)
    if (item) l.splice(Math.max(0, Math.min(index, l.length)), 0, item)
    return l
  })
}

export function updateItem(list: PlanItem[], uid: number, patch: Partial<MissionItem>): PlanItem[] {
  return list.map((i) => (i.uid === uid ? { ...i, ...patch } : i))
}

// ---- fence -------------------------------------------------------------

export type FenceShape =
  | { kind: 'polygon'; inclusion: boolean; items: PlanItem[] }
  | { kind: 'circle'; inclusion: boolean; item: PlanItem }
  | { kind: 'return'; item: PlanItem }

const isVertex = (c: number) => c === CMD.FENCE_POLYGON_INCLUSION || c === CMD.FENCE_POLYGON_EXCLUSION

/** Groups fence items into shapes; a polygon is the run of vertices its param 1 announces. */
export function fenceShapes(fence: PlanItem[]): FenceShape[] {
  const shapes: FenceShape[] = []
  let i = 0
  while (i < fence.length) {
    const item = fence[i]!
    if (isVertex(item.command)) {
      const count = Math.max(1, Math.round(item.param1 ?? 1))
      const run: PlanItem[] = []
      while (run.length < count && i < fence.length && fence[i]!.command === item.command)
        run.push(fence[i++]!)
      shapes.push({ kind: 'polygon', inclusion: item.command === CMD.FENCE_POLYGON_INCLUSION, items: run })
      continue
    }
    if (item.command === CMD.FENCE_CIRCLE_INCLUSION || item.command === CMD.FENCE_CIRCLE_EXCLUSION) {
      shapes.push({ kind: 'circle', inclusion: item.command === CMD.FENCE_CIRCLE_INCLUSION, item })
    } else if (item.command === CMD.FENCE_RETURN_POINT) {
      shapes.push({ kind: 'return', item })
    }
    i++
  }
  return shapes
}

/** Rebuilds the fence list from shapes, fixing every polygon's vertex count. */
export function fenceFromShapes(shapes: FenceShape[]): PlanItem[] {
  return shapes.flatMap((s) => {
    if (s.kind !== 'polygon') return [s.item]
    const count = s.items.length
    return s.items.map((v) => (v.param1 === count ? v : { ...v, param1: count }))
  })
}

export function fenceVertex(inclusion: boolean, at: LatLon, count: number): MissionItem {
  return {
    command: inclusion ? CMD.FENCE_POLYGON_INCLUSION : CMD.FENCE_POLYGON_EXCLUSION,
    frame: 'amsl',
    param1: count,
    param2: 0,
    param3: 0,
    param4: 0,
    lat_deg: at.lat,
    lon_deg: at.lon,
    alt_m: 0,
    autocontinue: true,
  }
}

export function fenceCircle(inclusion: boolean, at: LatLon, radiusM: number): MissionItem {
  return {
    ...fenceVertex(inclusion, at, radiusM),
    command: inclusion ? CMD.FENCE_CIRCLE_INCLUSION : CMD.FENCE_CIRCLE_EXCLUSION,
  }
}

/**
 * The fence return point. ArduPilot keeps only its position
 * (AC_PolyFence_loader writes lat/lon); Plane flies there on a breach at
 * FENCE_RETALT, so the altitude is always 0.
 */
export function fenceReturn(at: LatLon): MissionItem {
  return { ...fenceVertex(true, at, 0), command: CMD.FENCE_RETURN_POINT, frame: 'relative', alt_m: 0 }
}

export function rallyPoint(at: LatLon, altM: number): MissionItem {
  return { ...fenceVertex(true, at, 0), command: CMD.RALLY_POINT, frame: 'relative', param1: 0, alt_m: altM }
}

// ---- statistics ----------------------------------------------------------

export interface MissionStats {
  /**
   * Horizontal path length, home to the end (DO_JUMPs followed). Without the
   * legs from and to home while the vehicle has none yet (0°/0°).
   */
  distanceM: number
  /** Distance / cruise speed plus holds and delays; `null` without a speed. */
  timeS: number | null
  /** The mission ends in a loiter that never ends (LOITER_UNLIM). */
  endless: boolean
  /** Waypoints and other navigation items (home excluded). */
  navItems: number
}

/** Steps a mission walk may take before it is considered a loop. */
const MAX_WALK_STEPS = 10_000

const at = (i: MissionItem): LatLon => ({ lat: i.lat_deg, lon: i.lon_deg })

/** Whether an item has a place on the map; 0°/0° means "not known". */
export const hasPoint = (i: MissionItem) =>
  placementOf(i.command, i.lat_deg, i.lon_deg) === 'point' && (i.lat_deg !== 0 || i.lon_deg !== 0)

/** The items the drawn line passes, and the way back home if RTL ends it. */
export function missionPath(mission: MissionItem[]): { path: MissionItem[]; back: MissionItem[] } {
  const home = mission[0]
  if (!home) return { path: [], back: [] }
  // A vehicle that never had a position sends its home as 0°/0°.
  const path = hasPoint(home) ? [home] : []
  for (const item of mission.slice(1)) {
    if (item.command === CMD.RETURN_TO_LAUNCH) {
      return { path, back: hasPoint(home) && path.length > 1 ? [path[path.length - 1]!, home] : [] }
    }
    if (isNav(item.command) && hasPoint(item)) path.push(item)
  }
  return { path, back: [] }
}

/**
 * Walks the mission like the vehicle would (DO_JUMP repeats included) and
 * adds up the horizontal path and the waits. An estimate: climbs, turns and
 * acceleration are left out.
 */
export function missionStats(mission: MissionItem[], cruiseSpeedMps: number | null): MissionStats {
  const home = mission[0]
  const stats: MissionStats = { distanceM: 0, timeS: 0, endless: false, navItems: 0 }
  stats.navItems = mission.slice(1).filter((i) => isNav(i.command)).length
  if (!home) return { ...stats, timeS: null }
  // A vehicle that never had a position sends its home as 0°/0°.
  const homeAt = home.lat_deg !== 0 || home.lon_deg !== 0 ? at(home) : null
  let pos = homeAt
  const fly = (to: LatLon) => {
    if (pos) stats.distanceM += distanceM(pos, to)
    pos = to
  }
  let waitS = 0
  const jumpsLeft = new Map<number, number>()
  let seq = 1
  for (let steps = 0; seq < mission.length && steps < MAX_WALK_STEPS; steps++) {
    const item = mission[seq]!
    const point = hasPoint(item)
    switch (item.command) {
      case CMD.DO_JUMP: {
        const left = jumpsLeft.get(seq) ?? Math.round(item.param2 ?? 0)
        if (left < 0) {
          // Repeat −1: jump forever.
          stats.endless = true
          seq = mission.length
          continue
        }
        if (left > 0) {
          jumpsLeft.set(seq, left - 1)
          seq = Math.max(1, Math.round(item.param1 ?? 1))
          continue
        }
        break
      }
      case CMD.RETURN_TO_LAUNCH:
        if (homeAt) fly(homeAt)
        seq = mission.length
        continue
      case CMD.LOITER_UNLIM:
        if (point) fly(at(item))
        stats.endless = true
        seq = mission.length
        continue
      case CMD.WAYPOINT:
      case CMD.SPLINE_WAYPOINT:
      case CMD.LOITER_TIME:
      case CMD.DELAY:
      case CMD.CONDITION_DELAY:
        waitS += Math.max(0, item.param1 ?? 0)
        break
    }
    if (isNav(item.command) && point) fly(at(item))
    if (item.command === CMD.LAND || item.command === CMD.VTOL_LAND) break
    seq++
  }
  stats.timeS = cruiseSpeedMps && cruiseSpeedMps > 0 ? stats.distanceM / cruiseSpeedMps + waitS : null
  return stats
}

/** Whether two lists hold the same items (ids ignored). */
export function sameItems(a: readonly MissionItem[], b: readonly MissionItem[]): boolean {
  if (a.length !== b.length) return false
  return a.every((x, i) => {
    const y = b[i]!
    return (
      x.command === y.command &&
      x.frame === y.frame &&
      x.param1 === y.param1 &&
      x.param2 === y.param2 &&
      x.param3 === y.param3 &&
      x.param4 === y.param4 &&
      x.lat_deg === y.lat_deg &&
      x.lon_deg === y.lon_deg &&
      x.alt_m === y.alt_m &&
      x.autocontinue === y.autocontinue
    )
  })
}

// ---- history ---------------------------------------------------------------

/** Undo/redo of whole documents (they are small). */
export class History<T> {
  private past: T[] = []
  private future: T[] = []

  constructor(private readonly limit = 100) {}

  /** Records the state before a change. */
  record(state: T) {
    this.past.push(state)
    if (this.past.length > this.limit) this.past.shift()
    this.future = []
  }

  undo(current: T): T | null {
    const previous = this.past.pop()
    if (previous === undefined) return null
    this.future.push(current)
    return previous
  }

  redo(current: T): T | null {
    const next = this.future.pop()
    if (next === undefined) return null
    this.past.push(current)
    return next
  }

  get canUndo() {
    return this.past.length > 0
  }

  get canRedo() {
    return this.future.length > 0
  }

  clear() {
    this.past = []
    this.future = []
  }
}
