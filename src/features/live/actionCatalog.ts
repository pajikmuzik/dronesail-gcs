import type { Component } from 'vue'
import {
  Gauge,
  OctagonX,
  Power,
  House,
  MountainSnow,
  Navigation,
  Pause,
  PlaneLanding,
  PlaneTakeoff,
  Play,
  ShieldAlert,
} from '@lucide/vue'
import type { Family } from './liveLayout'

/**
 * Every item the Actions grid can show. All of them, Arm, the flight mode
 * list and the E-stop included, are chosen by the pilot (maintainer decision
 * 2026-12-11, ADR 0005); their confirmations never change. Reboot is not a
 * grid item: it is the icon at the top right of the card.
 */
export type ActionInput = 'takeoff_altitude' | 'altitude' | 'speed'

/**
 * How an action is confirmed before it is sent:
 * - `none`: sent at once (mode changes, RTL, land: a pilot needs them fast);
 * - `hold`: hold-to-confirm (takeoff, start mission), or a hold-confirm dialog (force arm).
 */
export type ActionConfirm = 'none' | 'hold'

/** How a grid item is drawn: a button, the mode list, the E-stop, or a hold button. */
export type ActionControl = 'button' | 'arm' | 'mode_list' | 'estop' | 'hold'

export interface ActionDef {
  id: string
  control: ActionControl
  icon: Component | null
  families: readonly Family[]
  /** A value the pilot enters first; such items span the whole grid row. */
  input?: ActionInput
  confirm: ActionConfirm
  /** Allowed only in this arming state (ArduPilot refuses otherwise). */
  needs?: 'armed' | 'disarmed'
  /** Mode actions: the ArduPilot mode name (`modes.rs`); resolved to a number per vehicle. */
  mode?: string
}

const FLYERS: readonly Family[] = ['copter', 'plane', 'quad_plane']
const ALL: readonly Family[] = ['copter', 'plane', 'quad_plane', 'rover']

const COMMANDS: readonly ActionDef[] = [
  { id: 'arm', control: 'arm', icon: Power, families: ALL, confirm: 'none' },
  { id: 'mode_list', control: 'mode_list', icon: null, families: ALL, confirm: 'none' },
  { id: 'estop', control: 'estop', icon: OctagonX, families: ALL, confirm: 'hold', needs: 'armed' },
  {
    id: 'takeoff',
    control: 'button',
    icon: PlaneTakeoff,
    families: FLYERS,
    input: 'takeoff_altitude',
    confirm: 'hold',
    needs: 'armed',
  },
  { id: 'land', control: 'button', icon: PlaneLanding, families: ['copter', 'quad_plane'], confirm: 'none' },
  { id: 'hold', control: 'button', icon: Pause, families: ['rover'], confirm: 'none' },
  { id: 'rtl', control: 'button', icon: House, families: ALL, confirm: 'none' },
  {
    id: 'change_altitude',
    control: 'button',
    icon: MountainSnow,
    families: FLYERS,
    input: 'altitude',
    confirm: 'none',
  },
  { id: 'change_speed', control: 'button', icon: Gauge, families: ALL, input: 'speed', confirm: 'none' },
  /*
   * MISSION_START, armed only (maintainer decision, M3, ADR 0006): ArduPilot
   * Copter enters AUTO and calls set_auto_armed(true) even when disarmed
   * (GCS_MAVLink_Copter.cpp), so the pilot arms first, on purpose.
   */
  { id: 'start_mission', control: 'hold', icon: Play, families: ALL, confirm: 'hold', needs: 'armed' },
  {
    id: 'force_arm',
    control: 'button',
    icon: ShieldAlert,
    families: ALL,
    confirm: 'hold',
    needs: 'disarmed',
  },
]

/** One-tap mode buttons that make sense for each family (ArduPilot names). */
const MODES: Record<Family, readonly string[]> = {
  copter: ['LOITER', 'ALT_HOLD', 'POSHOLD', 'STABILIZE', 'AUTO', 'GUIDED', 'BRAKE', 'SMART_RTL', 'CIRCLE'],
  plane: ['MANUAL', 'FBWA', 'FBWB', 'CRUISE', 'LOITER', 'CIRCLE', 'AUTO', 'GUIDED'],
  quad_plane: ['QHOVER', 'QLOITER', 'QLAND', 'QRTL', 'FBWA', 'CRUISE', 'LOITER', 'AUTO', 'GUIDED'],
  rover: ['MANUAL', 'ACRO', 'STEERING', 'LOITER', 'AUTO', 'GUIDED', 'SMART_RTL'],
}

export const modeActionId = (mode: string) => `mode:${mode}`

/** The actions offered for a family: commands first, then mode buttons. */
export function actionsForFamily(family: Family): ActionDef[] {
  return [
    ...COMMANDS.filter((a) => a.families.includes(family)),
    ...MODES[family].map((mode) => ({
      id: modeActionId(mode),
      control: 'button' as const,
      icon: Navigation,
      families: [family],
      confirm: 'none' as const,
      mode,
    })),
  ]
}

/** What each family shows on the grid until the pilot changes it. */
export const DEFAULT_ACTIONS: Record<Family, readonly string[]> = {
  copter: ['arm', 'mode_list', 'takeoff', 'land', 'rtl', 'mode:LOITER', 'mode:AUTO', 'estop'],
  plane: ['arm', 'mode_list', 'takeoff', 'rtl', 'mode:LOITER', 'mode:AUTO', 'mode:FBWA', 'estop'],
  quad_plane: ['arm', 'mode_list', 'takeoff', 'land', 'rtl', 'mode:QLOITER', 'mode:AUTO', 'estop'],
  rover: ['arm', 'mode_list', 'hold', 'rtl', 'mode:AUTO', 'mode:MANUAL', 'mode:GUIDED', 'estop'],
}

/**
 * A saved action list in today's ids. Before version 1, Arm, the mode list
 * and the E-stop were always shown and never in a saved list; they are put
 * back where they were, so an upgrade never takes the E-stop off a pilot's
 * screen.
 */
export function upgradeActions(ids: readonly string[], version: number): string[] {
  if (version >= 1) return [...ids]
  return ['arm', 'mode_list', ...ids, 'estop']
}

/** Items whose removal the action editor warns about. */
export const SAFETY_ITEMS: readonly string[] = ['arm', 'estop']
