import { describe, expect, it } from 'vitest'
import type { FirmwareBoard } from '@/services/firmwareApi'
import type { SerialPortInfo } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import {
  firmwareOf,
  flashPorts,
  losesParameters,
  matchingBoards,
  suggestBoard,
  vehiclesOnPort,
} from './firmwareView'

const board = (platform: string, board_id: number, patch: Partial<FirmwareBoard> = {}): FirmwareBoard => ({
  platform,
  board_id,
  brand: null,
  manufacturer: null,
  usb_ids: [{ vid: 0x1209, pid: 0x5741 }],
  bootloader_names: [`${platform}-BL`],
  vehicles: ['copter'],
  ...patch,
})
const BOARDS = [
  board('CubeOrange-bdshot', 140),
  board('CubeOrange', 140, { manufacturer: 'CubePilot' }),
  board('MatekH743', 1013, { manufacturer: 'Matek' }),
  board('Pixhawk6X', 53, { usb_ids: [{ vid: 0x3162, pid: 0x53 }] }),
]
const port = (patch: Partial<SerialPortInfo> = {}): SerialPortInfo => ({
  name: 'usb1',
  usb_vid: 0x1209,
  usb_pid: 0x5741,
  manufacturer: null,
  product: null,
  serial_number: null,
  hint: 'flight_controller',
  suggested_baud: null,
  ...patch,
})

describe('suggestBoard', () => {
  it('trusts the board id of the vehicle first and names the other builds', () => {
    expect(suggestBoard(BOARDS, 140, port({ product: 'MatekH743' }))).toEqual({
      platform: 'CubeOrange',
      by: 'vehicle',
      others: ['CubeOrange-bdshot'],
    })
    // A board ArduPilot has no firmware for is not replaced by a guess.
    expect(suggestBoard(BOARDS, 9999, port({ product: 'MatekH743' }))).toBeNull()
  })

  it('reads the USB name, of the firmware or of the bootloader', () => {
    expect(suggestBoard(BOARDS, null, port({ product: 'MatekH743' }))?.platform).toBe('MatekH743')
    expect(suggestBoard(BOARDS, null, port({ product: 'MatekH743-BL' }))).toMatchObject({
      platform: 'MatekH743',
      by: 'usb',
    })
  })

  it('takes USB ids only when no other board has them', () => {
    expect(suggestBoard(BOARDS, null, port())).toBeNull()
    expect(suggestBoard(BOARDS, null, port({ usb_vid: 0x3162, usb_pid: 0x53 }))?.platform).toBe('Pixhawk6X')
    expect(suggestBoard(BOARDS, null, null)).toBeNull()
  })
})

describe('matchingBoards', () => {
  it('finds a board by name, maker or number, names that start so first', () => {
    const names = (text: string) => matchingBoards(BOARDS, text).map((b) => b.platform)
    expect(names('')).toHaveLength(4)
    expect(names('matek')).toEqual(['MatekH743'])
    expect(names('cubepilot orange')).toEqual(['CubeOrange'])
    expect(names('1013')).toEqual(['MatekH743'])
    expect(names('nope')).toEqual([])
  })
})

describe('vehicles and ports', () => {
  it('knows which firmware a vehicle runs', () => {
    expect(firmwareOf(vehicle({ class: 'copter', mav_type: 2 }))).toBe('copter')
    expect(firmwareOf(vehicle({ class: 'copter', mav_type: 4 }))).toBe('helicopter')
    expect(firmwareOf(vehicle({ class: 'quad_plane', mav_type: 1 }))).toBe('plane')
    expect(firmwareOf(vehicle({ class: 'boat', mav_type: 11 }))).toBe('rover')
    expect(firmwareOf(vehicle({ class: 'other', mav_type: 5 }))).toBe('antenna_tracker')
    expect(firmwareOf(vehicle({ class: 'other', mav_type: 0 }))).toBeNull()
  })

  it('knows when parameters are lost', () => {
    expect(losesParameters('copter', 'helicopter')).toBe(false)
    expect(losesParameters('plane', 'plane')).toBe(false)
    expect(losesParameters('copter', 'plane')).toBe(true)
  })

  it('never offers a radio or a port that is not USB', () => {
    const ports = [
      port(),
      port({ name: 'radio', hint: 'telemetry_radio' }),
      port({ name: 'bt', usb_vid: null }),
    ]
    expect(flashPorts(ports).map((p) => p.name)).toEqual(['usb1'])
  })

  it('finds the vehicles heard on a port, not the silent ones', () => {
    const serial = link({ id: 7, config: { kind: 'serial', port: 'usb1', baud: 115200 } })
    const here = vehicle({ system_id: 1, links: [7] })
    const silent = vehicle({ system_id: 2, links: [7], stale: true })
    const other = vehicle({ system_id: 3, links: [1] })
    expect(vehiclesOnPort('usb1', [serial, link()], [here, silent, other])).toEqual([here])
  })
})
