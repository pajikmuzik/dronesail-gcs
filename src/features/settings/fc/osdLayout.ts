/**
 * Where ArduPilot draws each OSD item (ADR 0014), so the editor can show the
 * six screens as a grid of character cells. The shapes and widths follow
 * `libraries/AP_OSD/AP_OSD_Screen.cpp`; every value is an example. No OSD font
 * is copied: cells hold plain text or the name of a symbol the canvas draws
 * itself.
 */

// ---- displays and grids -----------------------------------------------------------

/** `OSD_TYPE` / `OSD_TYPE2` (`AP_OSD::osd_types`). */
export const OSD_TYPE = { none: 0, max7456: 1, sitl: 2, msp: 3, txOnly: 4, displayPort: 5 } as const

/** What the vehicle's one or two displays need from the editor. */
export interface OsdDisplays {
  /** ArduPilot draws the characters itself. */
  drawn: boolean
  /** Analog video (or the simulator's window): 30 columns, 16 or 13 rows. */
  analog: boolean
  /** MSP DisplayPort: the grid is chosen per screen (`OSDn_TXT_RES`). */
  displayPort: boolean
  /** DJI goggles over MSP draw their own items at ArduPilot's positions. */
  msp: boolean
}

export function displaysOf(type: number | null, type2: number | null): OsdDisplays {
  const has = (t: number) => type === t || type2 === t
  const analog = has(OSD_TYPE.max7456) || has(OSD_TYPE.sitl)
  const displayPort = has(OSD_TYPE.displayPort)
  return { drawn: analog || displayPort, analog, displayPort, msp: has(OSD_TYPE.msp) }
}

export interface OsdGrid {
  id: 'pal' | 'ntsc' | 'sd' | 'hd50' | 'hd60' | 'hd53'
  cols: number
  rows: number
}

const PAL: OsdGrid = { id: 'pal', cols: 30, rows: 16 }
/** The bottom three rows do not exist on an NTSC camera. */
const NTSC: OsdGrid = { id: 'ntsc', cols: 30, rows: 13 }
/** By `OSDn_TXT_RES` (`AP_OSD_MSP_DisplayPort::clear`). */
const DISPLAY_PORT: readonly OsdGrid[] = [
  { id: 'sd', cols: 30, rows: 16 },
  { id: 'hd50', cols: 50, rows: 18 },
  { id: 'hd60', cols: 60, rows: 22 },
  { id: 'hd53', cols: 53, rows: 20 },
]

/**
 * The grids a screen can appear on. PAL or NTSC is decided by the camera, not
 * by a parameter, so the pilot picks which one to look at.
 */
export function gridsFor(displays: OsdDisplays, txtRes: number | null): OsdGrid[] {
  const port = displays.displayPort ? [DISPLAY_PORT[txtRes ?? 0] ?? DISPLAY_PORT[0]!] : []
  return displays.displayPort && !displays.analog ? port : [PAL, NTSC, ...port]
}

// ---- cells -----------------------------------------------------------------------

/** One character cell: text (a unit counts as one cell), or a symbol by name. */
export interface OsdCell {
  col: number
  row: number
  text?: string
  symbol?: OsdSymbol
}

export type OsdSymbol =
  | 'arrow'
  | 'aspd'
  | 'batt'
  | 'centre'
  | 'clock'
  | 'eff'
  | 'fence'
  | 'gspd'
  | 'hdop'
  | 'home'
  | 'line'
  | 'link'
  | 'lock'
  | 'pitch'
  | 'rngf'
  | 'roll'
  | 'rssi'
  | 'rung'
  | 'sat'
  | 'terrain'
  | 'tick'
  | 'trip'
  | 'up'
  | 'wind'
  | 'wp'
  | 'xtrack'

/** Unit symbols by `OSD_UNITS`: metric, imperial, SI, aviation (`AP_OSD_AbstractScreen::u_icon`). */
const UNIT_TEXT: Record<string, readonly [string, string, string, string]> = {
  alt: ['m', 'ft', 'm', 'ft'],
  dist: ['m', 'ft', 'm', 'ft'],
  spd: ['km/h', 'mph', 'm/s', 'kn'],
  vspd: ['m/s', 'ft/s', 'm/s', 'ft/m'],
  temp: ['°C', '°F', '°C', '°C'],
}
/** Unit symbols that do not follow `OSD_UNITS`. */
const FIXED_TEXT = new Set(['V', 'A', 'W', 'mAh', 'mW', 'rpm', 'k', '°', 'dB', 'dBm'])

export interface OsdStyle {
  /** `OSD_UNITS`. */
  units: number
  /** `OSD_OPTIONS` bit 0: a decimal point shares the cell of the digit before it. */
  decimalPack: boolean
  /** `OSD_SB_H_OFS`, `OSD_SB_V_EXT`: the sidebars' distance and extra height. */
  sidebarOffset: number
  sidebarExtend: number
}

/** `{name}` is one symbol or unit cell, anything else one character per cell. */
function run(text: string, col: number, row: number, style: OsdStyle): OsdCell[] {
  const packed = style.decimalPack ? /\{([^}]+)\}|\d\.(?=\d)|./g : /\{([^}]+)\}|./g
  return [...text.matchAll(packed)].map((m, i) => {
    const at = { col: col + i, row }
    const name = m[1]
    if (name === undefined) return { ...at, text: m[0] }
    const unit = UNIT_TEXT[name]
    if (unit) return { ...at, text: unit[style.units] ?? unit[0] }
    return FIXED_TEXT.has(name) ? { ...at, text: name } : { ...at, symbol: name as OsdSymbol }
  })
}

// ---- items -----------------------------------------------------------------------

export const OSD_GROUPS = ['flight', 'power', 'navigation', 'motors', 'radio', 'other'] as const
export type OsdGroup = (typeof OSD_GROUPS)[number]

/** Room an item can take around its position, where that is more than its example shows. */
interface Extent {
  left: number
  right: number
  up: number
  down: number
}

interface ItemSpec {
  group: OsdGroup
  /** Example rows as `[dx, dy, text]`. */
  rows: (style: OsdStyle) => readonly (readonly [number, number, string])[]
  extent?: Extent
  /** Large and drawn first, so other items are meant to lie on it. */
  backdrop?: true
}

const item = (group: OsdGroup, text: string, more: Partial<ItemSpec> = {}): ItemSpec => ({
  group,
  rows: () => [[0, 0, text]],
  ...more,
})

/** Longest visible part of a message; a longer one scrolls (`message_visible_width`). */
const MESSAGE_COLS = 26

function sidebars(style: OsdStyle): [number, number, string][] {
  const rows = 7 + 2 * Math.max(0, style.sidebarExtend)
  const middle = Math.floor(rows / 2)
  const right = 16 + style.sidebarOffset
  return Array.from({ length: rows }, (_, dy) =>
    dy === middle
      ? [
          [0, dy, ' 24{spd}{rung}'],
          [right, dy, '{rung}42{alt}'],
        ]
      : [
          [4, dy, '{rung}'],
          [right, dy, '{rung}'],
        ],
  ).flat() as [number, number, string][]
}

/** In the order ArduPilot draws them: a later item covers an earlier one (`AP_OSD_Screen::draw`). */
const ITEMS: Record<string, ItemSpec> = {
  SIDEBARS: { group: 'flight', rows: sidebars, backdrop: true },
  MESSAGE: item('other', 'PREARM: CHECK COMPASS', {
    extent: { left: 0, right: MESSAGE_COLS - 1, up: 0, down: 0 },
    backdrop: true,
  }),
  HORIZON: {
    group: 'flight',
    rows: () => [[-4, 0, '{line}{line}{line}{line}{centre}{line}{line}{line}{line}']],
    extent: { left: 4, right: 4, up: 4, down: 4 },
    backdrop: true,
  },
  COMPASS: { group: 'flight', rows: () => [[-4, 0, 'W{tick}{tick}{tick}N{tick}{tick}{tick}E']] },
  ALTITUDE: item('flight', '  42{alt}'),
  TER_HGT: item('flight', '  38{alt}{terrain}'),
  RNGF: item('flight', '{rngf} 2.4{dist}'),
  WAYPOINT: item('navigation', '{wp} 3{arrow} 240{dist}'),
  XTRACK: item('navigation', '{xtrack}  18{dist}'),
  BAT_VOLT: item('power', '{batt}15.8{V}'),
  BAT2_VLT: item('power', '{batt}15.6{V}'),
  AVGCELLV: item('power', '{batt}3.95{V}'),
  ACRVOLT: item('power', '{batt}4.02{V}'),
  RESTVOLT: item('power', '{batt}16.1{V}'),
  RSSI: item('radio', '{rssi}87'),
  LINK_Q: item('radio', '{link}99'),
  CURRENT: item('power', '12.4{A}'),
  BATUSED: item('power', ' 640{mAh}'),
  BAT2USED: item('power', ' 580{mAh}'),
  SATS: item('navigation', '{sat}{sat}14'),
  FLTMODE: item('flight', 'LOIT{lock}'),
  GSPEED: item('flight', '{gspd}{arrow} 24{spd}'),
  ASPEED: item('flight', '{aspd}  26{spd}'),
  ASPD1: item('flight', '{aspd}  26{spd}'),
  ASPD2: item('flight', '{aspd}  25{spd}'),
  VSPEED: item('flight', '{up}1.2{vspd}'),
  THROTTLE: item('flight', ' 38%'),
  HEADING: item('flight', '  2{°}'),
  WIND: item('flight', '{wind}{arrow} 3.2{spd}'),
  HOME: item('navigation', '{home}{arrow} 132{dist}'),
  RPM: item('motors', '5200{rpm}'),
  FENCE: item('navigation', '{fence}'),
  ROLL: item('flight', '{roll}  3{°}'),
  PITCH: item('flight', '{pitch} -2{°}'),
  TEMP: item('other', ' 31{temp}'),
  BTEMP: item('other', ' 29{temp}'),
  ATEMP: item('other', ' 18{temp}'),
  HDOP: item('navigation', '{hdop}{hdop}0.80'),
  FLTIME: item('other', '{clock}  6:24'),
  CLK: item('other', '{clock}14:05'),
  VTX_PWR: item('radio', ' 200{mW}'),
  ESCTEMP: item('motors', ' 54{temp}'),
  ESCRPM: item('motors', '6.20{k}{rpm}'),
  ESCAMPS: item('motors', ' 8.4{A}'),
  GPSLAT: item('navigation', '{sat}  12.3456789'),
  GPSLONG: item('navigation', '{sat}  23.4567890'),
  PLUSCODE: item('navigation', '8FXR0000+00'),
  DIST: item('navigation', '{trip}1250{dist}'),
  STATS: {
    group: 'other',
    rows: () => [
      [2, 0, 'MAX'],
      [0, 1, '{gspd}  48{spd}'],
      [0, 2, ' 31.5{A}'],
      [0, 3, '  120{alt}'],
      [0, 4, '{home} 640{dist}'],
      [0, 5, '{trip}1250{dist}'],
    ],
  },
  CLIMBEFF: item('power', '{up}{eff}1.6{dist}'),
  EFF: item('power', '{eff} 95{mAh}'),
  CALLSIGN: item('other', 'CALLSIGN'),
  CURRENT2: item('power', '11.8{A}'),
  RC_PWR: item('radio', '100{mW}'),
  RSSIDBM: item('radio', '{rssi} -62{dBm}'),
  RC_SNR: item('radio', '{rssi}  9{dB}'),
  RC_ANT: item('radio', '{rssi}1'),
  RC_LQ: item('radio', '{link}99'),
}

/** Only DJI goggles show these; ArduPilot's own drawing leaves them out. */
const MSP_ONLY: Record<string, ItemSpec> = {
  CRSSHAIR: { group: 'flight', rows: () => [[-1, 0, '{line}{centre}{line}']] },
  HOMEDIST: item('navigation', '{home}132{dist}'),
  HOMEDIR: item('navigation', '{arrow}'),
  POWER: item('power', ' 196{W}'),
  CELLVOLT: item('power', '3.95{V}'),
  BATTBAR: item('power', '{batt}{batt}{batt}{batt}{batt}'),
  ARMING: item('flight', 'DISARMED'),
}

/** The drawn items that goggles show too (`AP_MSP::init_osd`). */
const MSP_SHARED = new Set(
  (
    'RSSI BAT_VOLT HORIZON SIDEBARS MESSAGE FLTMODE CURRENT BATUSED GSPEED SATS ALTITUDE GPSLONG GPSLAT ' +
    'PITCH ROLL HEADING VSPEED ESCTEMP CLK'
  ).split(' '),
)

/** An item of a newer firmware: shown and movable, its look unknown. */
const UNKNOWN: ItemSpec = item('other', '?')

export function groupOfItem(id: string): OsdGroup {
  return (ITEMS[id] ?? MSP_ONLY[id] ?? UNKNOWN).group
}

/** Items whose name the app knows; others go by their parameter's name. */
export function isKnownItem(id: string): boolean {
  return id in ITEMS || id in MSP_ONLY
}

/** Whether any of the vehicle's displays shows the item. */
function shownOn(id: string, displays: OsdDisplays): boolean {
  if (id in MSP_ONLY) return displays.msp
  if (displays.drawn || !displays.msp) return true
  return MSP_SHARED.has(id) || !(id in ITEMS)
}

// ---- elements: what lies on the canvas ----------------------------------------------

export interface Limits {
  minX: number
  maxX: number
  minY: number
  maxY: number
}

/** One thing on a screen that has a place: an item, a menu line, the menu's Save button. */
export interface OsdElement {
  id: string
  /** Parameters that hold its place, and its switch if it has one. */
  xName: string
  yName: string
  enName: string | null
  x: number
  y: number
  on: boolean
  backdrop: boolean
  /** Its cells if it were at `x`, `y`; those outside the picture included. */
  cellsAt: (x: number, y: number) => OsdCell[]
  /** The positions where all of it is in the picture. */
  limits: (grid: OsdGrid) => Limits
}

type Values = ReadonlyMap<string, number | null>

function limitsOf({ left, right, up, down }: Extent) {
  return (grid: OsdGrid): Limits => ({
    minX: left,
    maxX: Math.max(left, grid.cols - 1 - right),
    minY: up,
    maxY: Math.max(up, grid.rows - 1 - down),
  })
}

function element(
  id: string,
  names: Pick<OsdElement, 'xName' | 'yName' | 'enName'>,
  values: Values,
  rest: Pick<OsdElement, 'cellsAt' | 'limits'> & { backdrop?: boolean },
): OsdElement | null {
  const x = values.get(names.xName) ?? null
  const y = values.get(names.yName) ?? null
  if (x === null || y === null) return null
  const on = names.enName === null || (values.get(names.enName) ?? 0) !== 0
  return { id, ...names, x, y, on, backdrop: false, ...rest }
}

/** The items of screen 1–4 the vehicle has and its displays show, in drawing order. */
export function screenItems(
  screen: number,
  values: Values,
  displays: OsdDisplays,
  style: OsdStyle,
): OsdElement[] {
  const prefix = `OSD${screen}_`
  const ids = [...values.keys()].flatMap((n) =>
    n.startsWith(prefix) && n.endsWith('_EN') ? [n.slice(prefix.length, -3)] : [],
  )
  const order = [...Object.keys(ITEMS), ...Object.keys(MSP_ONLY)]
  const rank = (id: string) => (order.includes(id) ? order.indexOf(id) : order.length)
  return ids
    .filter((id) => shownOn(id, displays))
    .sort((a, b) => rank(a) - rank(b))
    .flatMap((id) => {
      const spec = ITEMS[id] ?? MSP_ONLY[id] ?? UNKNOWN
      const cells = spec.rows(style).flatMap(([dx, dy, text]) => run(text, dx, dy, style))
      const cols = cells.map((c) => c.col)
      const rows = cells.map((c) => c.row)
      const extent = spec.extent ?? {
        left: Math.abs(Math.min(0, ...cols)),
        right: Math.max(...cols),
        up: Math.abs(Math.min(0, ...rows)),
        down: Math.max(...rows),
      }
      const at = { xName: `${prefix}${id}_X`, yName: `${prefix}${id}_Y`, enName: `${prefix}${id}_EN` }
      const made = element(id, at, values, {
        backdrop: spec.backdrop,
        cellsAt: (x, y) => cells.map((c) => ({ ...c, col: c.col + x, row: c.row + y })),
        limits: limitsOf(extent),
      })
      return made ? [made] : []
    })
}

// ---- menu screens 5 and 6 ------------------------------------------------------------

export const isMenuScreen = (screen: number) => screen === 5 || screen === 6
export const MENU_LINE_COUNT = 9
/** Menus are laid out for the smallest grid: `_X` 0–29, `_Y` 0–15. */
export const MENU_GRID = PAL
/** A line's value always starts here, wherever its name is (`AP_OSD_ParamScreen::draw_parameter`). */
export const MENU_VALUE_COL = 19
/** The last line of a menu: "REBOOT", or "SAVE" once a value was changed. */
export const SAVE_ID = 'SAVE'
const SAVE_TEXT = 'REBOOT'

/** The largest X at which a name and its colon end before the value. */
export const menuNameMaxX = (name: string) => Math.max(0, MENU_VALUE_COL - name.length - 1)

/** What a menu line shows, as far as the app knows. */
export interface MenuText {
  /** The parameter's name; `null` while it is not known. */
  name: string | null
  value: string
}

const plain = (text: string, col: number, row: number): OsdCell[] =>
  [...text].map((char, i) => ({ col: col + i, row, text: char }))

/** The nine lines and the Save button of screen 5 or 6. */
export function menuElements(screen: number, values: Values, lines: readonly MenuText[]): OsdElement[] {
  const prefix = `OSD${screen}_`
  const made = Array.from({ length: MENU_LINE_COUNT }, (_, i) => {
    const name = lines[i]?.name ?? '?'
    const value = lines[i]?.value ?? ''
    const line = `${prefix}PARAM${i + 1}_`
    return element(String(i + 1), { xName: `${line}X`, yName: `${line}Y`, enName: `${line}EN` }, values, {
      cellsAt: (x, y) => [...plain(`${name}:`, x, y), ...plain(value, MENU_VALUE_COL, y)],
      limits: (grid) => ({ minX: 0, maxX: menuNameMaxX(name), minY: 0, maxY: grid.rows - 1 }),
    })
  })
  const save = element(
    SAVE_ID,
    { xName: `${prefix}SAVE_X`, yName: `${prefix}SAVE_Y`, enName: null },
    values,
    {
      cellsAt: (x, y) => plain(SAVE_TEXT, x, y),
      limits: limitsOf({ left: 0, right: SAVE_TEXT.length - 1, up: 0, down: 0 }),
    },
  )
  return [...made, save].filter((e) => e !== null)
}

// ---- moving and checking ---------------------------------------------------------------

export interface Place {
  x: number
  y: number
}

/**
 * The nearest position where all of the element is in the picture. An axis
 * the move did not change since `from` stays, even outside the picture: only
 * what the pilot moved is written.
 */
export function clampPlace(e: OsdElement, at: Place, grid: OsdGrid, from?: Place): Place {
  const { minX, maxX, minY, maxY } = e.limits(grid)
  const within = (v: number, min: number, max: number) => Math.min(max, Math.max(min, Math.round(v)))
  return {
    x: at.x === from?.x ? at.x : within(at.x, minX, maxX),
    y: at.y === from?.y ? at.y : within(at.y, minY, maxY),
  }
}

const inGrid = (c: OsdCell, grid: OsdGrid) =>
  c.col >= 0 && c.col < grid.cols && c.row >= 0 && c.row < grid.rows

/** The cells that are in the picture; the rest is cut off at its edge. */
export const visibleCells = (e: OsdElement, at: Place, grid: OsdGrid): OsdCell[] =>
  e.cellsAt(at.x, at.y).filter((c) => inGrid(c, grid))

export type OsdProblem = { kind: 'outside' } | { kind: 'cut' } | { kind: 'overlap'; ids: string[] }

/** What the pilot would not see on this grid, for each element that is on. */
export function problemsOf(elements: readonly OsdElement[], grid: OsdGrid): Map<string, OsdProblem> {
  const found = new Map<string, OsdProblem>()
  const on = elements.filter((e) => e.on)
  const taken = new Map<string, string>()
  const hits = new Map<string, Set<string>>()
  const hit = (a: string, b: string) => hits.set(a, (hits.get(a) ?? new Set()).add(b))
  for (const e of on) {
    const cells = visibleCells(e, e, grid)
    if (cells.length === 0) {
      found.set(e.id, { kind: 'outside' })
      continue
    }
    const { minX, maxX, minY, maxY } = e.limits(grid)
    if (e.x < minX || e.x > maxX || e.y < minY || e.y > maxY) found.set(e.id, { kind: 'cut' })
    if (e.backdrop) continue
    for (const c of cells) {
      const key = `${c.col},${c.row}`
      const other = taken.get(key)
      if (other !== undefined && other !== e.id) {
        hit(e.id, other)
        hit(other, e.id)
      }
      taken.set(key, e.id)
    }
  }
  for (const [id, others] of hits) if (!found.has(id)) found.set(id, { kind: 'overlap', ids: [...others] })
  return found
}
