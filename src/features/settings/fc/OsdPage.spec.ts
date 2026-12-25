import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMetaResult, ParamResult, ParamSetResult } from '@/services/paramsApi'
import type { OsdMenuLine, OsdMenuResult } from '@/services/osdApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import OsdPage from './OsdPage.vue'
import { NUDGE_SETTLE_MS } from './useOsdChanges'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number, held: boolean) => Promise<ParamSetResult>>()
const menuRead = vi.fn<(id: number, screen: number) => Promise<OsdMenuResult>>()
const menuSet =
  vi.fn<
    (id: number, screen: number, line: number, to: OsdMenuLine, held: boolean) => Promise<OsdMenuResult>
  >()

vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsSet: (id: number, name: string, value: number, held: boolean) => paramsSet(id, name, value, held),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: (): Promise<ParamMetaResult> =>
    Promise.resolve({
      outcome: 'done',
      meta: { vehicle: 'copter', version: '4.7.1', source: 'bundled', params: [] },
      matches_firmware: true,
      available_version: null,
    }),
  paramMetaDownload: vi.fn(),
}))
vi.mock('@/services/osdApi', () => ({
  osdMenuRead: (id: number, screen: number) => menuRead(id, screen),
  osdMenuSet: (id: number, screen: number, line: number, to: OsdMenuLine, held: boolean) =>
    menuSet(id, screen, line, to, held),
}))

const item = (id: string, en: number, x: number, y: number, screen = 1) => ({
  [`OSD${screen}_${id}_EN`]: en,
  [`OSD${screen}_${id}_X`]: x,
  [`OSD${screen}_${id}_Y`]: y,
})
const LIST: Record<string, number> = {
  OSD_TYPE: 1,
  OSD_TYPE2: 0,
  OSD_UNITS: 0,
  OSD_OPTIONS: 1,
  OSD1_ENABLE: 1,
  OSD2_ENABLE: 0,
  OSD5_ENABLE: 1,
  ...item('ALTITUDE', 1, 23, 8),
  ...item('RSSI', 1, 1, 1),
  ...item('WIND', 0, 2, 12),
  ...item('ARMING', 1, 1, 1),
  ...Object.fromEntries(
    Array.from({ length: 9 }, (_, i) => [
      [`OSD5_PARAM${i + 1}_EN`, 1],
      [`OSD5_PARAM${i + 1}_X`, 2],
      [`OSD5_PARAM${i + 1}_Y`, i + 2],
    ]).flat() as [string, number][],
  ),
  OSD5_SAVE_X: 23,
  OSD5_SAVE_Y: 11,
  ATC_RAT_RLL_P: 0.135,
  RC7_OPTION: 9,
}
const listOf = (values: Record<string, number>): ParamResult => ({
  outcome: 'done',
  list: {
    system_id: 1,
    params: Object.entries(values).map(([name, value], index) => ({
      name,
      value,
      param_type: name === 'ATC_RAT_RLL_P' ? 'float' : 'int16',
      index,
      default_value: null,
    })),
    source: 'ftp',
    has_defaults: false,
    revision: 0,
    duration_ms: 10,
  },
})

function setVehicle(patch: Partial<VehicleInfo> = {}) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle(patch)] }
}

let page: VueWrapper
async function open(patch: Partial<VehicleInfo> = {}, values = LIST) {
  download.mockResolvedValue(listOf(values))
  page = mountWithApp(OsdPage, { attachTo: document.body })
  setVehicle(patch)
  await flushPromises()
}
const at = (testid: string) => page.get(`[data-testid="${testid}"]`)
const has = (testid: string) => page.find(`[data-testid="${testid}"]`).exists()
const place = (id: string) => {
  const { x, y } = (at(`osd-item-${id}`).element as SVGElement).dataset
  return [Number(x), Number(y)]
}
const writes = () => paramsSet.mock.calls.map(([, name, value]) => [name, value])

/** One screen pixel is one unit of the drawing: cells of 12 × 18. */
const px = (col: number, row: number) => ({ clientX: col * 12 + 6, clientY: row * 18 + 9 })
const pointer = { pointerId: 1, button: 0 }
async function drag(from: [number, number], to: [number, number], end = 'pointerup') {
  const canvas = at('osd-canvas')
  await canvas.trigger('pointerdown', { ...pointer, ...px(...from) })
  await canvas.trigger('pointermove', { ...pointer, ...px(...to) })
  if (end) await canvas.trigger(end, { ...pointer, ...px(...to) })
  await flushPromises()
}
async function pickScreen(n: number) {
  const button = at('osd-screens')
    .findAll('button')
    .find((b) => b.text() === `Screen ${n}`)!
  await button.trigger('click')
  await flushPromises()
}
async function hold(testid: string) {
  await at(testid).trigger('pointerdown')
  vi.advanceTimersByTime(1600)
  await flushPromises()
}

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance', 'setTimeout', 'clearTimeout'],
  })
  vi.spyOn(SVGElement.prototype, 'getBoundingClientRect').mockReturnValue({
    left: 0,
    top: 0,
    width: 360,
    height: 288,
  } as DOMRect)
  download.mockReset()
  paramsSet.mockReset()
  menuRead.mockReset()
  menuSet.mockReset()
  paramsSet.mockImplementation((_id, name, value) =>
    Promise.resolve({
      outcome: 'done',
      param: { name, value, param_type: 'int16', index: 0, default_value: null },
    }),
  )
})
afterEach(() => {
  page.unmount()
  vi.useRealTimers()
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('OSD page', () => {
  it('says when the firmware has no OSD, and when the OSD is off', async () => {
    await open({}, { ATC_RAT_RLL_P: 0.1 })
    expect(has('osd-none')).toBe(true)
    page.unmount()
    await open({}, { OSD_TYPE: 0 })
    expect(has('osd-off')).toBe(true)
    expect(has('osd-editor')).toBe(false)
  })

  it('draws what is on and lists what the display can show', async () => {
    await open()
    expect(place('ALTITUDE')).toEqual([23, 8])
    expect(has('osd-item-WIND')).toBe(false)
    expect(has('osd-pick-WIND')).toBe(true)
    // Only DJI goggles show the armed state as an item.
    expect(has('osd-pick-ARMING')).toBe(false)
  })

  it('writes a drop once, X then Y, and undo puts both back', async () => {
    await open()
    await drag([25, 8], [15, 4], '')
    expect(place('ALTITUDE')).toEqual([13, 4])
    expect(writes()).toEqual([])
    await at('osd-canvas').trigger('pointerup', { ...pointer, ...px(15, 4) })
    await flushPromises()
    expect(writes()).toEqual([
      ['OSD1_ALTITUDE_X', 13],
      ['OSD1_ALTITUDE_Y', 4],
    ])
    await at('osd-undo').trigger('click')
    await flushPromises()
    expect(writes().slice(2)).toEqual([
      ['OSD1_ALTITUDE_X', 23],
      ['OSD1_ALTITUDE_Y', 8],
    ])
    expect(place('ALTITUDE')).toEqual([23, 8])
    expect(at('osd-undo').attributes('disabled')).toBeDefined()
  })

  it('keeps an item in the picture and writes nothing for a tap or a drag broken off', async () => {
    await open()
    await drag([25, 8], [25, 8])
    await drag([25, 8], [10, 2], 'pointercancel')
    expect(writes()).toEqual([])
    expect(place('ALTITUDE')).toEqual([23, 8])
    await drag([25, 8], [40, 8])
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 25]])
  })

  it('writes arrow-key steps together once they stop', async () => {
    await open()
    await at('osd-pick-ALTITUDE').trigger('click')
    for (const key of ['ArrowLeft', 'ArrowLeft', 'ArrowUp'])
      await at('osd-canvas').trigger('keydown', { key })
    expect(place('ALTITUDE')).toEqual([21, 7])
    expect(writes()).toEqual([])
    vi.advanceTimersByTime(NUDGE_SETTLE_MS)
    await flushPromises()
    expect(writes()).toEqual([
      ['OSD1_ALTITUDE_X', 21],
      ['OSD1_ALTITUDE_Y', 7],
    ])
  })

  it('keeps finished steps but not an unfinished drag when the page is left', async () => {
    await open()
    await drag([25, 8], [15, 4], '')
    page.unmount()
    await flushPromises()
    expect(writes()).toEqual([])
    await open()
    await at('osd-pick-ALTITUDE').trigger('click')
    await at('osd-canvas').trigger('keydown', { key: 'ArrowUp' })
    page.unmount()
    await flushPromises()
    expect(writes()).toEqual([['OSD1_ALTITUDE_Y', 7]])
  })

  it('stops after a failed write and shows what the vehicle holds', async () => {
    await open()
    paramsSet.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'no_reply' } })
    await drag([25, 8], [15, 4])
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 13]])
    expect(place('ALTITUDE')).toEqual([23, 8])
    expect(at('osd-undo').attributes('disabled')).toBeDefined()
  })

  it('writes nothing on an armed vehicle without a hold', async () => {
    await open({ armed: true })
    await drag([25, 8], [15, 4])
    await at('osd-toggle-WIND').trigger('click')
    await flushPromises()
    expect(writes()).toEqual([])
    expect(place('ALTITUDE')).toEqual([13, 4])
    expect(at('osd-change-bar').text()).toContain('3 values wait')
    await hold('osd-write-hold')
    expect(writes()).toEqual([
      ['OSD1_ALTITUDE_X', 13],
      ['OSD1_ALTITUDE_Y', 4],
      ['OSD1_WIND_EN', 1],
    ])
  })

  it('does not write waiting changes by itself after disarming, and can discard them', async () => {
    await open({ armed: true })
    await drag([25, 8], [15, 4])
    setVehicle({ armed: false })
    await flushPromises()
    expect(writes()).toEqual([])
    expect(has('osd-write')).toBe(true)
    await at('osd-discard').trigger('click')
    expect(place('ALTITUDE')).toEqual([23, 8])
    expect(writes()).toEqual([])
  })

  it('stops between X and Y when the vehicle arms, and keeps the rest for a hold', async () => {
    await open()
    paramsSet.mockImplementationOnce((_id, name, value) => {
      // The list is already read, so arming does not read it again.
      setVehicle({ armed: true, param_revision: 0 })
      return Promise.resolve({
        outcome: 'done',
        param: { name, value, param_type: 'int16', index: 0, default_value: null },
      })
    })
    await drag([25, 8], [15, 4])
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 13]])
    expect(at('osd-change-bar').text()).toContain('1 value waits')
    expect(place('ALTITUDE')).toEqual([13, 4])
  })

  it('keeps a change for a hold when the core finds the vehicle armed', async () => {
    await open()
    paramsSet.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'armed' } })
    await drag([25, 8], [15, 4])
    expect(paramsSet.mock.calls).toEqual([[1, 'OSD1_ALTITUDE_X', 13, false]])
    expect(place('ALTITUDE')).toEqual([13, 4])
    setVehicle({ armed: true, param_revision: 0 })
    await flushPromises()
    await hold('osd-write-hold')
    expect(paramsSet.mock.calls.slice(1)).toEqual([
      [1, 'OSD1_ALTITUDE_X', 13, true],
      [1, 'OSD1_ALTITUDE_Y', 4, true],
    ])
  })

  it('writes only the axis that moved, also for an item outside the picture', async () => {
    await open({}, { ...LIST, OSD1_ALTITUDE_Y: 20 })
    await at('osd-pick-ALTITUDE').trigger('click')
    await at('osd-canvas').trigger('keydown', { key: 'ArrowLeft' })
    vi.advanceTimersByTime(NUDGE_SETTLE_MS)
    await flushPromises()
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 22]])
  })

  it('keeps the newest position when the vehicle arms with several moves queued', async () => {
    await open()
    let answer: () => void = () => {}
    paramsSet.mockImplementationOnce(
      (_id, name, value) =>
        new Promise((resolve) => {
          answer = () =>
            resolve({
              outcome: 'done',
              param: { name, value, param_type: 'int16', index: 0, default_value: null },
            })
        }),
    )
    await drag([25, 8], [15, 4])
    await drag([15, 4], [12, 6])
    await drag([12, 6], [14, 9])
    setVehicle({ armed: true, param_revision: 0 })
    answer()
    await flushPromises()
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 13]])
    expect(place('ALTITUDE')).toEqual([12, 9])
    await hold('osd-write-hold')
    expect(writes().slice(1)).toEqual([
      ['OSD1_ALTITUDE_Y', 9],
      ['OSD1_ALTITUDE_X', 12],
    ])
  })

  it('writes finished steps but not an unfinished drag when the screen is changed', async () => {
    await open()
    await drag([25, 8], [15, 4], '')
    await pickScreen(2)
    expect(writes()).toEqual([])
    await pickScreen(1)
    await at('osd-pick-ALTITUDE').trigger('click')
    await at('osd-canvas').trigger('keydown', { key: 'ArrowUp' })
    await pickScreen(2)
    expect(writes()).toEqual([['OSD1_ALTITUDE_Y', 7]])
  })

  it('keeps finished steps when the canvas is tapped or another item is turned on', async () => {
    await open()
    await at('osd-pick-ALTITUDE').trigger('click')
    await at('osd-canvas').trigger('keydown', { key: 'ArrowUp' })
    await drag([25, 7], [25, 7])
    expect(place('ALTITUDE')).toEqual([23, 7])
    await at('osd-toggle-WIND').trigger('click')
    await flushPromises()
    expect(writes()).toEqual([
      ['OSD1_ALTITUDE_Y', 7],
      ['OSD1_WIND_EN', 1],
    ])
  })

  it('only drops steps that are not written yet when undo is pressed', async () => {
    await open()
    await drag([25, 8], [15, 8])
    await at('osd-canvas').trigger('keydown', { key: 'ArrowUp' })
    await at('osd-undo').trigger('click')
    vi.advanceTimersByTime(NUDGE_SETTLE_MS)
    await flushPromises()
    expect(place('ALTITUDE')).toEqual([13, 8])
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 13]])
  })

  it('keeps what was not written when the vehicle stops answering', async () => {
    await open()
    paramsSet.mockImplementationOnce((_id, name, value) => {
      setVehicle({ stale: true, param_revision: 0 })
      return Promise.resolve({
        outcome: 'done',
        param: { name, value, param_type: 'int16', index: 0, default_value: null },
      })
    })
    await drag([25, 8], [15, 4])
    expect(writes()).toEqual([['OSD1_ALTITUDE_X', 13]])
    expect(at('osd-change-bar').text()).toContain('1 value is not written yet')
    expect(at('osd-write').attributes('disabled')).toBeDefined()
    setVehicle({ param_revision: 0 })
    await flushPromises()
    await at('osd-write').trigger('click')
    await flushPromises()
    expect(writes().slice(1)).toEqual([['OSD1_ALTITUDE_Y', 4]])
  })

  it('keeps steps that end while the vehicle is silent', async () => {
    await open()
    await at('osd-pick-ALTITUDE').trigger('click')
    await at('osd-canvas').trigger('keydown', { key: 'ArrowUp' })
    setVehicle({ stale: true, param_revision: 0 })
    vi.advanceTimersByTime(NUDGE_SETTLE_MS)
    await flushPromises()
    expect(writes()).toEqual([])
    expect(at('osd-change-bar').text()).toContain('1 value is not written yet')
  })

  it('drops everything that waits when another vehicle is shown', async () => {
    await open({ armed: true })
    await drag([25, 8], [15, 4])
    download.mockResolvedValue({ outcome: 'failed', error: { kind: 'no_reply' } })
    setVehicle({ system_id: 2 })
    await flushPromises()
    setVehicle({ armed: true })
    await flushPromises()
    expect(has('osd-write-hold')).toBe(false)
    expect(writes()).toEqual([])
  })

  it('reads the list again when a screen is turned on', async () => {
    await open()
    await pickScreen(2)
    expect(has('osd-empty-off')).toBe(true)
    download.mockResolvedValue(listOf({ ...LIST, OSD2_ENABLE: 1, ...item('ALTITUDE', 1, 3, 3, 2) }))
    await at('osd-screen-enable').get('button').trigger('click')
    await flushPromises()
    expect(writes()).toEqual([['OSD2_ENABLE', 1]])
    expect(download).toHaveBeenCalledTimes(2)
    expect(place('ALTITUDE')).toEqual([3, 3])
  })
})

describe('OSD menu screens', () => {
  const line: OsdMenuLine = { param: 'ATC_RAT_RLL_P', kind: 'number', min: 0.01, max: 0.5, increment: 0.01 }
  const nine = [line, ...Array.from({ length: 8 }, () => null)]

  async function chooseOption() {
    await at('osd-pick-2').trigger('click')
    const search = at('osd-param-search')
    await search.setValue('rc7')
    await search.trigger('keydown', { key: 'Enter' })
    await flushPromises()
  }

  it('shows the lines with their values, and puts another setting on one', async () => {
    menuRead.mockResolvedValue({ outcome: 'done', lines: nine })
    const kept: OsdMenuLine = { param: 'RC7_OPTION', kind: 'aux_function', min: 0, max: 105, increment: 1 }
    menuSet.mockResolvedValue({ outcome: 'done', lines: [kept] })
    await open()
    await pickScreen(5)
    expect(menuRead).toHaveBeenCalledWith(1, 5)
    expect(at('osd-item-1').text().replace(/\s/g, '')).toBe('ATC_RAT_RLL_P:0.135')
    await chooseOption()
    expect(menuSet).not.toHaveBeenCalled()
    await at('osd-line-write').trigger('click')
    await flushPromises()
    expect(menuSet).toHaveBeenCalledWith(1, 5, 2, { ...kept, min: 0, max: 0, increment: 0 }, false)
    expect(at('osd-pick-2').text()).toContain('RC7_OPTION')
    expect(writes()).toEqual([])
  })

  it('reads the other menu once a line has been written', async () => {
    menuRead.mockResolvedValue({ outcome: 'done', lines: nine })
    let answer: (result: OsdMenuResult) => void = () => {}
    menuSet.mockReturnValue(new Promise((resolve) => (answer = resolve)))
    await open({}, { ...LIST, OSD6_ENABLE: 1, OSD6_PARAM1_EN: 1, OSD6_PARAM1_X: 2, OSD6_PARAM1_Y: 2 })
    await pickScreen(5)
    await chooseOption()
    await at('osd-line-write').trigger('click')
    await pickScreen(6)
    expect(menuRead).toHaveBeenCalledTimes(1)
    answer({ outcome: 'failed', error: { kind: 'no_reply' } })
    await flushPromises()
    expect(menuRead).toHaveBeenLastCalledWith(1, 6)
    expect(has('osd-menu-state')).toBe(false)
  })

  it('needs a hold on an armed vehicle', async () => {
    menuRead.mockResolvedValue({ outcome: 'done', lines: nine })
    menuSet.mockResolvedValue({ outcome: 'failed', error: { kind: 'no_reply' } })
    await open({ armed: true })
    await pickScreen(5)
    await chooseOption()
    expect(has('osd-line-write')).toBe(false)
    await hold('osd-line-hold')
    expect(menuSet).toHaveBeenCalledTimes(1)
  })

  it('keeps the edited line for a hold when the vehicle has just armed', async () => {
    const fresh = () => Promise.resolve<OsdMenuResult>({ outcome: 'done', lines: structuredClone(nine) })
    menuRead.mockImplementation(fresh)
    menuSet.mockResolvedValue({ outcome: 'failed', error: { kind: 'armed' } })
    await open()
    await pickScreen(5)
    await at('osd-pick-1').trigger('click')
    const search = at('osd-param-search')
    await search.setValue('rc7')
    await search.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    await at('osd-line-write').trigger('click')
    await flushPromises()
    expect(menuSet.mock.lastCall?.[4]).toBe(false)
    expect(menuRead).toHaveBeenCalledTimes(2)
    setVehicle({ armed: true, param_revision: 0 })
    await flushPromises()
    await hold('osd-line-hold')
    expect(menuSet).toHaveBeenCalledTimes(2)
    expect(menuSet.mock.lastCall?.[3].param).toBe('RC7_OPTION')
    expect(menuSet.mock.lastCall?.[4]).toBe(true)
  })

  it('says why the menu could not be read, and reads it again', async () => {
    menuRead.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'no_reply' } })
    await open()
    await pickScreen(5)
    expect(at('osd-menu-state').text()).toContain("didn't answer")
    menuRead.mockResolvedValue({ outcome: 'done', lines: nine })
    await at('osd-menu-retry').trigger('click')
    await flushPromises()
    expect(has('osd-menu-state')).toBe(false)
  })
})
