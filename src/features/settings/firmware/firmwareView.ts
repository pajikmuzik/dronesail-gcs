import type { FirmwareBoard, FirmwareVehicle } from '@/services/firmwareApi'
import type { LinkInfo, SerialPortInfo, VehicleInfo } from '@/services/gcsApi'

/** `MAV_TYPE` values ArduPilot has a firmware of its own for. */
const MAV_TYPE_HELICOPTER = 4
const MAV_TYPE_ANTENNA_TRACKER = 5
const MAV_TYPE_AIRSHIP = 7

/** The firmware a connected vehicle runs; `null` when its type does not say. */
export function firmwareOf(vehicle: Pick<VehicleInfo, 'class' | 'mav_type'>): FirmwareVehicle | null {
  if (vehicle.mav_type === MAV_TYPE_HELICOPTER) return 'helicopter'
  if (vehicle.mav_type === MAV_TYPE_ANTENNA_TRACKER) return 'antenna_tracker'
  if (vehicle.mav_type === MAV_TYPE_AIRSHIP) return 'blimp'
  switch (vehicle.class) {
    case 'copter':
      return 'copter'
    case 'plane':
    case 'quad_plane':
      return 'plane'
    case 'rover':
    case 'boat':
      return 'rover'
    case 'sub':
      return 'sub'
    default:
      return null
  }
}

/** Copter and Helicopter are two builds of one firmware; every other change of type drops the parameters. */
export function losesParameters(from: FirmwareVehicle, to: FirmwareVehicle): boolean {
  const family = (v: FirmwareVehicle) => (v === 'helicopter' ? 'copter' : v)
  return family(from) !== family(to)
}

/** Ports a board can be flashed on: its own USB, never a telemetry radio. */
export function flashPorts(ports: readonly SerialPortInfo[]): SerialPortInfo[] {
  return ports.filter((p) => p.usb_vid !== null && p.hint !== 'telemetry_radio')
}

/** The vehicles heard on a serial port. */
export function vehiclesOnPort(
  port: string,
  links: readonly LinkInfo[],
  vehicles: readonly VehicleInfo[],
): VehicleInfo[] {
  const ids = links.filter((l) => l.config.kind === 'serial' && l.config.port === port).map((l) => l.id)
  return vehicles.filter((v) => !v.stale && v.links.some((id) => ids.includes(id)))
}

export interface BoardSuggestion {
  platform: string
  by: 'vehicle' | 'usb'
  /** Other builds for the same board, e.g. `-bdshot`. */
  others: string[]
}

const plain = (name: string) => name.toLowerCase().replace(/[^a-z0-9+]/g, '')

/** The plain build comes before its variants (`CubeOrange` before `CubeOrange-bdshot`). */
function suggest(boards: readonly FirmwareBoard[], by: BoardSuggestion['by']): BoardSuggestion | null {
  const names = boards.map((b) => b.platform).sort((a, b) => a.length - b.length || a.localeCompare(b))
  return names[0] ? { platform: names[0], by, others: names.slice(1) } : null
}

/**
 * The board to preselect. The vehicle's own board id is certain; else the USB
 * product name, which ArduPilot sets to the build's name (its bootloader adds
 * `-BL`); else USB ids that only one board has: most share theirs.
 */
export function suggestBoard(
  boards: readonly FirmwareBoard[],
  boardId: number | null,
  port: Pick<SerialPortInfo, 'product' | 'usb_vid' | 'usb_pid'> | null,
): BoardSuggestion | null {
  if (boardId !== null) {
    return suggest(
      boards.filter((b) => b.board_id === boardId),
      'vehicle',
    )
  }
  if (!port) return null
  const product = plain(port.product ?? '')
  if (product !== '') {
    const named = boards.filter((b) => [b.platform, ...b.bootloader_names].some((n) => plain(n) === product))
    const ids = new Set(named.map((b) => b.board_id))
    if (ids.size === 1) return suggest(named, 'usb')
  }
  const same = boards.filter((b) => b.usb_ids.some((u) => u.vid === port.usb_vid && u.pid === port.usb_pid))
  return new Set(same.map((b) => b.board_id)).size === 1 ? suggest(same, 'usb') : null
}

/** Rows the board picker shows at most; typing narrows them. */
export const MAX_BOARDS_SHOWN = 60

/** Boards whose name, maker or number has every word typed. */
export function matchingBoards(boards: readonly FirmwareBoard[], text: string): FirmwareBoard[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean)
  const found = boards.filter((b) => {
    const all = `${b.platform} ${b.brand ?? ''} ${b.manufacturer ?? ''} ${b.board_id}`.toLowerCase()
    return words.every((w) => all.includes(w))
  })
  const first = words[0]
  if (first) {
    const rank = (b: FirmwareBoard) => (b.platform.toLowerCase().startsWith(first) ? 0 : 1)
    found.sort((a, b) => rank(a) - rank(b))
  }
  return found
}
