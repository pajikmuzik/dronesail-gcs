import { describe, expect, it } from 'vitest'
import {
  clampPlace,
  displaysOf,
  gridsFor,
  menuElements,
  problemsOf,
  screenItems,
  visibleCells,
  type OsdElement,
  type OsdStyle,
} from './osdLayout'

const STYLE: OsdStyle = { units: 0, decimalPack: true, sidebarOffset: 0, sidebarExtend: 0 }
const ANALOG = displaysOf(1, 0)
const [PAL, NTSC] = gridsFor(ANALOG, null) as [ReturnType<typeof gridsFor>[0], ReturnType<typeof gridsFor>[0]]

/** ArduPilot's defaults for the items of screen 1 (EN, X, Y). */
const DEFAULTS: Record<string, [number, number, number]> = {
  ALTITUDE: [1, 23, 8],
  BAT_VOLT: [1, 24, 1],
  RSSI: [1, 1, 1],
  CURRENT: [1, 25, 2],
  BATUSED: [1, 23, 3],
  SATS: [1, 1, 3],
  FLTMODE: [1, 2, 8],
  MESSAGE: [1, 2, 6],
  GSPEED: [1, 2, 14],
  HORIZON: [1, 14, 8],
  HOME: [1, 14, 1],
  HEADING: [1, 13, 2],
  THROTTLE: [1, 24, 11],
  COMPASS: [1, 15, 3],
  VSPEED: [1, 24, 9],
  GPSLAT: [1, 9, 13],
  GPSLONG: [1, 9, 14],
  WIND: [0, 2, 12],
  ARMING: [1, 1, 1],
  CELLVOLT: [1, 1, 1],
}
function values(items: Record<string, [number, number, number]>, screen = 1) {
  return new Map(
    Object.entries(items).flatMap(([id, [en, x, y]]) => [
      [`OSD${screen}_${id}_EN`, en] as const,
      [`OSD${screen}_${id}_X`, x] as const,
      [`OSD${screen}_${id}_Y`, y] as const,
    ]),
  )
}
const find = (list: OsdElement[], id: string) => list.find((e) => e.id === id)!
const only = (id: string, at: [number, number, number], style = STYLE) =>
  find(screenItems(1, values({ [id]: at }), ANALOG, style), id)
const textOf = (e: OsdElement) =>
  e
    .cellsAt(0, 0)
    .map((c) => c.text ?? '□')
    .join('')

describe('grids', () => {
  it('offers PAL and NTSC for analog video and the chosen size for DisplayPort', () => {
    expect(gridsFor(ANALOG, null).map((g) => `${g.cols}x${g.rows}`)).toEqual(['30x16', '30x13'])
    expect(gridsFor(displaysOf(5, 0), 2)).toEqual([{ id: 'hd60', cols: 60, rows: 22 }])
    expect(gridsFor(displaysOf(1, 5), 1).map((g) => g.id)).toEqual(['pal', 'ntsc', 'hd50'])
  })
})

describe('items', () => {
  it('leaves out what the display does not show', () => {
    const ids = (type: number) =>
      screenItems(1, values(DEFAULTS), displaysOf(type, 0), STYLE).map((e) => e.id)
    expect(ids(1)).toContain('COMPASS')
    expect(ids(1)).not.toContain('ARMING')
    expect(ids(3)).toContain('ARMING')
    expect(ids(3)).not.toContain('COMPASS')
  })

  it('finds nothing wrong with the default layout on PAL, and the lost rows on NTSC', () => {
    const items = screenItems(1, values(DEFAULTS), ANALOG, STYLE)
    expect([...problemsOf(items, PAL)]).toEqual([])
    expect([...problemsOf(items, NTSC).entries()].sort()).toEqual([
      ['GPSLAT', { kind: 'outside' }],
      ['GPSLONG', { kind: 'outside' }],
      ['GSPEED', { kind: 'outside' }],
    ])
  })

  it('packs a decimal point into the digit before it, as the vehicle does', () => {
    const packed = only('BAT_VOLT', [1, 0, 0])
    expect(packed.cellsAt(0, 0).map((c) => c.text)).toEqual([undefined, '1', '5.', '8', 'V'])
    expect(only('BAT_VOLT', [1, 0, 0], { ...STYLE, decimalPack: false }).cellsAt(0, 0)).toHaveLength(6)
  })

  it('draws units by OSD_UNITS', () => {
    expect(textOf(only('GSPEED', [1, 0, 0]))).toBe('□□ 24km/h')
    expect(textOf(only('GSPEED', [1, 0, 0], { ...STYLE, units: 3 }))).toBe('□□ 24kn')
  })

  it('draws the sidebars with their distance and height', () => {
    const cells = only('SIDEBARS', [1, 4, 5], { ...STYLE, sidebarOffset: 2, sidebarExtend: 1 }).cellsAt(4, 5)
    expect(Math.max(...cells.map((c) => c.row))).toBe(5 + 9 - 1)
    expect(cells.some((c) => c.col === 4 + 18 && c.row === 5)).toBe(true)
  })

  it('shows an item of a newer firmware at its position', () => {
    const e = only('NEW_THING', [1, 5, 6])
    expect(visibleCells(e, e, PAL)).toEqual([{ col: 5, row: 6, text: '?' }])
  })

  it('draws in the order of ArduPilot, large items first', () => {
    const ids = screenItems(1, values(DEFAULTS), ANALOG, STYLE).map((e) => e.id)
    expect(ids.slice(0, 3)).toEqual(['MESSAGE', 'HORIZON', 'COMPASS'])
  })
})

describe('moving', () => {
  it('keeps all of an item in the picture', () => {
    expect(clampPlace(only('BAT_VOLT', [1, 0, 0]), { x: 40, y: -3 }, PAL)).toEqual({ x: 25, y: 0 })
    // The horizon is placed by its centre and can move four cells each way.
    expect(clampPlace(only('HORIZON', [1, 0, 0]), { x: 0, y: 20 }, PAL)).toEqual({ x: 4, y: 11 })
    expect(clampPlace(only('MESSAGE', [1, 0, 0]), { x: 20, y: 2 }, PAL)).toEqual({ x: 4, y: 2 })
  })
})

describe('problems', () => {
  it('names the items that cover each other, but not what lies on the horizon', () => {
    const items = screenItems(
      1,
      values({ RSSI: [1, 1, 1], SATS: [1, 3, 1], HORIZON: [1, 14, 8], HEADING: [1, 14, 8] }),
      ANALOG,
      STYLE,
    )
    expect(Object.fromEntries(problemsOf(items, PAL))).toEqual({
      RSSI: { kind: 'overlap', ids: ['SATS'] },
      SATS: { kind: 'overlap', ids: ['RSSI'] },
    })
  })

  it('says when an item is cut off, and ignores items that are off', () => {
    const items = screenItems(1, values({ BAT_VOLT: [1, 27, 1], WIND: [0, 28, 1] }), ANALOG, STYLE)
    expect(Object.fromEntries(problemsOf(items, PAL))).toEqual({ BAT_VOLT: { kind: 'cut' } })
  })
})

describe('menu screens', () => {
  const menu = (x: number) =>
    menuElements(
      5,
      new Map<string, number>([
        ['OSD5_PARAM1_EN', 1],
        ['OSD5_PARAM1_X', x],
        ['OSD5_PARAM1_Y', 2],
        ['OSD5_SAVE_X', 23],
        ['OSD5_SAVE_Y', 11],
      ]),
      [{ name: 'ATC_RAT_RLL_P', value: '0.135' }],
    )

  it('keeps the value in its column while the name moves', () => {
    const line = find(menu(2), '1')
    const at = (x: number) => line.cellsAt(x, 2).filter((c) => c.col >= 19)
    expect(at(2).map((c) => c.text)).toEqual([...'0.135'])
    expect(at(4)).toEqual(at(2))
    expect(clampPlace(line, { x: 29, y: 2 }, PAL)).toEqual({ x: 5, y: 2 })
  })

  it('has the Save button, which cannot be turned off', () => {
    const save = find(menu(2), 'SAVE')
    expect(save.enName).toBeNull()
    expect(save.on).toBe(true)
    expect(clampPlace(save, { x: 29, y: 20 }, PAL)).toEqual({ x: 24, y: 15 })
  })

  it('says when a name runs into its value', () => {
    expect(problemsOf(menu(12), PAL).get('1')).toEqual({ kind: 'cut' })
    expect(problemsOf(menu(2), PAL).size).toBe(0)
  })
})
