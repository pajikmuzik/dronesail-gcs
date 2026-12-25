import type { Family } from '@/features/live/liveLayout'

/**
 * The mission commands the editor offers, with the params ArduPilot reads
 * for each (ardupilot.org "Mission Command List" and `AP_Mission.cpp`,
 * checked against master d0846bf). Params a family ignores are not shown
 * for it; a file or vehicle may still carry them, and they are kept.
 */

/** How a param is shown and converted. */
export type ParamUnit =
  | 'distance' // metres, shown as m or ft
  | 'speed' // m/s, shown as m/s or mph
  | 'time' // seconds
  | 'angle' // degrees
  | 'count'
  | 'pwm' // microseconds
  | 'percent'
  | 'seq' // a mission item number (DO_JUMP)
  | 'choice'

export interface ParamSpec {
  /** MAVLink param number, 1–4. */
  param: 1 | 2 | 3 | 4
  /** i18n key under `plan.params`. */
  key: string
  unit: ParamUnit
  /** Value of a new item; `null` is unset (sent as 0). */
  initial: number | null
  min?: number
  max?: number
  step?: number
  /** For `choice`: value → i18n key under `plan.choices`. */
  choices?: { value: number; key: string }[]
  /** Families that use it; all of the command's families when omitted. */
  families?: Family[]
}

/**
 * Where the item is: `point` items have a map position and an altitude;
 * `altitude` items only an altitude (lat/lon 0, e.g. TAKEOFF); `none` items
 * neither.
 */
export type Placement = 'point' | 'altitude' | 'none'

export interface CommandDef {
  id: number
  /** i18n key under `plan.commands`. */
  key: string
  kind: 'nav' | 'do' | 'condition'
  placement: Placement
  families: Family[]
  params: ParamSpec[]
}

export const CMD = {
  WAYPOINT: 16,
  LOITER_UNLIM: 17,
  LOITER_TURNS: 18,
  LOITER_TIME: 19,
  RETURN_TO_LAUNCH: 20,
  LAND: 21,
  TAKEOFF: 22,
  LOITER_TO_ALT: 31,
  SPLINE_WAYPOINT: 82,
  VTOL_TAKEOFF: 84,
  VTOL_LAND: 85,
  DELAY: 93,
  CONDITION_DELAY: 112,
  CONDITION_YAW: 115,
  DO_JUMP: 177,
  DO_CHANGE_SPEED: 178,
  DO_SET_RELAY: 181,
  DO_SET_SERVO: 183,
  DO_LAND_START: 189,
  DO_SET_ROI: 201,
  DO_SET_CAM_TRIGG_DIST: 206,
  DO_VTOL_TRANSITION: 3000,
  FENCE_RETURN_POINT: 5000,
  FENCE_POLYGON_INCLUSION: 5001,
  FENCE_POLYGON_EXCLUSION: 5002,
  FENCE_CIRCLE_INCLUSION: 5003,
  FENCE_CIRCLE_EXCLUSION: 5004,
  RALLY_POINT: 5100,
} as const

const ALL: Family[] = ['copter', 'plane', 'quad_plane', 'rover']
const AIR: Family[] = ['copter', 'plane', 'quad_plane']
const FIXED_WING: Family[] = ['plane', 'quad_plane']
const MULTIROTOR_ROVER: Family[] = ['copter', 'rover']

const holdTime: ParamSpec = {
  param: 1,
  key: 'holdTime',
  unit: 'time',
  initial: 0,
  min: 0,
  max: 65535,
  step: 1,
}
/** Plane keeps the loiter direction in the sign of the radius. */
const loiterRadius: ParamSpec = {
  param: 3,
  key: 'loiterRadius',
  unit: 'distance',
  initial: 0,
  min: -255,
  max: 255,
  step: 1,
  families: FIXED_WING,
}

export const COMMANDS: CommandDef[] = [
  {
    id: CMD.WAYPOINT,
    key: 'waypoint',
    kind: 'nav',
    placement: 'point',
    families: ALL,
    params: [
      { ...holdTime, families: MULTIROTOR_ROVER },
      {
        param: 2,
        key: 'acceptRadius',
        unit: 'distance',
        initial: 0,
        min: 0,
        max: 255,
        step: 1,
        families: FIXED_WING,
      },
      {
        param: 3,
        key: 'passRadius',
        unit: 'distance',
        initial: 0,
        min: 0,
        max: 255,
        step: 1,
        families: FIXED_WING,
      },
    ],
  },
  {
    id: CMD.SPLINE_WAYPOINT,
    key: 'splineWaypoint',
    kind: 'nav',
    placement: 'point',
    families: ['copter'],
    params: [holdTime],
  },
  {
    id: CMD.TAKEOFF,
    key: 'takeoff',
    kind: 'nav',
    placement: 'altitude',
    families: AIR,
    params: [
      {
        param: 1,
        key: 'minPitch',
        unit: 'angle',
        initial: 15,
        min: 0,
        max: 45,
        step: 1,
        families: FIXED_WING,
      },
    ],
  },
  {
    id: CMD.VTOL_TAKEOFF,
    key: 'vtolTakeoff',
    kind: 'nav',
    placement: 'altitude',
    families: ['quad_plane'],
    params: [],
  },
  {
    id: CMD.LOITER_UNLIM,
    key: 'loiterUnlim',
    kind: 'nav',
    placement: 'point',
    families: AIR,
    params: [loiterRadius],
  },
  {
    id: CMD.LOITER_TURNS,
    key: 'loiterTurns',
    kind: 'nav',
    placement: 'point',
    families: AIR,
    params: [
      { param: 1, key: 'turns', unit: 'count', initial: 1, min: 0, max: 255, step: 1 },
      { ...loiterRadius, families: ALL },
    ],
  },
  {
    id: CMD.LOITER_TIME,
    key: 'loiterTime',
    kind: 'nav',
    placement: 'point',
    families: ALL,
    params: [{ ...holdTime, key: 'loiterTime' }, loiterRadius],
  },
  {
    id: CMD.LOITER_TO_ALT,
    key: 'loiterToAlt',
    kind: 'nav',
    placement: 'point',
    families: FIXED_WING,
    params: [{ param: 2, key: 'loiterRadius', unit: 'distance', initial: 0, min: -255, max: 255, step: 1 }],
  },
  { id: CMD.RETURN_TO_LAUNCH, key: 'rtl', kind: 'nav', placement: 'none', families: ALL, params: [] },
  { id: CMD.LAND, key: 'land', kind: 'nav', placement: 'point', families: AIR, params: [] },
  {
    id: CMD.VTOL_LAND,
    key: 'vtolLand',
    kind: 'nav',
    placement: 'point',
    families: ['quad_plane'],
    params: [],
  },
  {
    id: CMD.DELAY,
    key: 'delay',
    kind: 'nav',
    placement: 'none',
    families: ALL,
    params: [{ param: 1, key: 'delay', unit: 'time', initial: 5, min: 0, step: 1 }],
  },
  {
    id: CMD.CONDITION_DELAY,
    key: 'conditionDelay',
    kind: 'condition',
    placement: 'none',
    families: ALL,
    params: [{ param: 1, key: 'delay', unit: 'time', initial: 5, min: 0, step: 1 }],
  },
  {
    id: CMD.CONDITION_YAW,
    key: 'conditionYaw',
    kind: 'condition',
    placement: 'none',
    families: MULTIROTOR_ROVER,
    params: [
      { param: 1, key: 'heading', unit: 'angle', initial: 0, min: 0, max: 360, step: 1 },
      { param: 2, key: 'yawRate', unit: 'angle', initial: 0, min: 0, step: 1 },
      {
        param: 3,
        key: 'direction',
        unit: 'choice',
        initial: 1,
        choices: [
          { value: 1, key: 'clockwise' },
          { value: -1, key: 'counterClockwise' },
        ],
      },
      {
        param: 4,
        key: 'yawReference',
        unit: 'choice',
        initial: 0,
        choices: [
          { value: 0, key: 'absolute' },
          { value: 1, key: 'relative' },
        ],
      },
    ],
  },
  {
    id: CMD.DO_JUMP,
    key: 'doJump',
    kind: 'do',
    placement: 'none',
    families: ALL,
    params: [
      { param: 1, key: 'jumpTarget', unit: 'seq', initial: 1, min: 1, step: 1 },
      { param: 2, key: 'repeat', unit: 'count', initial: 1, min: -1, step: 1 },
    ],
  },
  {
    id: CMD.DO_CHANGE_SPEED,
    key: 'doChangeSpeed',
    kind: 'do',
    placement: 'none',
    families: ALL,
    params: [
      {
        param: 1,
        key: 'speedType',
        unit: 'choice',
        initial: 1,
        choices: [
          { value: 0, key: 'airspeed' },
          { value: 1, key: 'groundspeed' },
        ],
      },
      { param: 2, key: 'speed', unit: 'speed', initial: 5, min: -1, step: 0.5 },
      { param: 3, key: 'throttle', unit: 'percent', initial: -1, min: -1, max: 100, step: 1 },
    ],
  },
  {
    id: CMD.DO_SET_ROI,
    key: 'doSetRoi',
    kind: 'do',
    placement: 'point',
    families: MULTIROTOR_ROVER,
    params: [],
  },
  {
    id: CMD.DO_SET_SERVO,
    key: 'doSetServo',
    kind: 'do',
    placement: 'none',
    families: ALL,
    params: [
      { param: 1, key: 'servo', unit: 'count', initial: 9, min: 1, max: 32, step: 1 },
      { param: 2, key: 'pwm', unit: 'pwm', initial: 1500, min: 0, max: 3000, step: 10 },
    ],
  },
  {
    id: CMD.DO_SET_RELAY,
    key: 'doSetRelay',
    kind: 'do',
    placement: 'none',
    families: ALL,
    params: [
      { param: 1, key: 'relay', unit: 'count', initial: 0, min: 0, max: 15, step: 1 },
      {
        param: 2,
        key: 'relayState',
        unit: 'choice',
        initial: 1,
        choices: [
          { value: 0, key: 'off' },
          { value: 1, key: 'on' },
        ],
      },
    ],
  },
  {
    id: CMD.DO_SET_CAM_TRIGG_DIST,
    key: 'doSetCamTriggDist',
    kind: 'do',
    placement: 'none',
    families: ALL,
    params: [{ param: 1, key: 'triggerDistance', unit: 'distance', initial: 0, min: 0, step: 1 }],
  },
  {
    id: CMD.DO_LAND_START,
    key: 'doLandStart',
    kind: 'do',
    placement: 'point',
    families: FIXED_WING,
    params: [],
  },
  {
    id: CMD.DO_VTOL_TRANSITION,
    key: 'doVtolTransition',
    kind: 'do',
    placement: 'none',
    families: ['quad_plane'],
    params: [
      {
        param: 1,
        key: 'vtolState',
        unit: 'choice',
        initial: 4,
        choices: [
          { value: 3, key: 'multicopter' },
          { value: 4, key: 'fixedWing' },
        ],
      },
    ],
  },
]

/** Fence and rally items; edited with their own tools, not picked from a list. */
export const FENCE_COMMANDS = [
  CMD.FENCE_RETURN_POINT,
  CMD.FENCE_POLYGON_INCLUSION,
  CMD.FENCE_POLYGON_EXCLUSION,
  CMD.FENCE_CIRCLE_INCLUSION,
  CMD.FENCE_CIRCLE_EXCLUSION,
] as const

const BY_ID = new Map(COMMANDS.map((c) => [c.id, c]))

export function commandDef(id: number): CommandDef | undefined {
  return BY_ID.get(id)
}

/** Commands a family can use, in catalogue order. */
export function commandsFor(family: Family): CommandDef[] {
  return COMMANDS.filter((c) => c.families.includes(family))
}

/** Params of a command that a family reads. */
export function paramsFor(def: CommandDef, family: Family): ParamSpec[] {
  return def.params.filter((p) => (p.families ?? def.families).includes(family))
}

/**
 * Where an item is drawn. Unknown commands with a non-zero position count
 * as points, so nothing a file brought in is hidden.
 */
export function placementOf(command: number, lat: number, lon: number): Placement {
  const def = commandDef(command)
  if (def) return def.placement
  if (command >= CMD.FENCE_RETURN_POINT && command <= CMD.RALLY_POINT) return 'point'
  return lat !== 0 || lon !== 0 ? 'point' : 'none'
}

/** Navigation commands move the vehicle; the rest act on the way. */
export function isNav(command: number): boolean {
  const def = commandDef(command)
  return def ? def.kind === 'nav' : command < 100
}
