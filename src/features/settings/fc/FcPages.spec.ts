import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMeta, ParamMetaResult, ParamResult, ParamSetResult } from '@/services/paramsApi'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import en from '@/i18n/en.json'
import EkfPage from './EkfPage.vue'
import FrameTypePage from './FrameTypePage.vue'
import OtherPage from './OtherPage.vue'
import PortsPage from './PortsPage.vue'
import RcInputPage from './RcInputPage.vue'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number) => Promise<ParamSetResult>>()

const meta = (name: string, patch: Partial<ParamMeta> = {}): ParamMeta => ({
  name,
  display_name: name,
  description: '',
  units: null,
  unit_text: null,
  min: null,
  max: null,
  increment: null,
  options: [],
  bits: [],
  reboot_required: false,
  read_only: false,
  advanced: false,
  ...patch,
})
const options = (list: Record<number, string>) =>
  Object.entries(list).map(([value, label]) => ({ value: Number(value), label }))
const META: ParamMeta[] = [
  meta('FRAME_CLASS', {
    reboot_required: true,
    options: options({ 0: 'Undefined', 1: 'Quad', 2: 'Hexa', 7: 'Tri' }),
  }),
  meta('FRAME_TYPE', { reboot_required: true, options: options({ 0: 'Plus', 1: 'X', 3: 'H' }) }),
  meta('BATT_FS_LOW_ACT', { options: options({ 0: 'Warn only', 1: 'Land', 2: 'RTL' }) }),
  meta('RTL_ALT_M', { units: 'm', min: 0, max: 300 }),
  meta('AHRS_EKF_TYPE', { options: options({ 2: 'Enable EKF2', 3: 'Enable EKF3' }) }),
  meta('SERIAL0_PROTOCOL', { options: options({ [-1]: 'None', 2: 'MAVLink2', 5: 'GPS' }) }),
]

vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsSet: (id: number, name: string, value: number) => paramsSet(id, name, value),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: (): Promise<ParamMetaResult> =>
    Promise.resolve({
      outcome: 'done',
      meta: { vehicle: 'copter', version: '4.7.1', source: 'bundled', params: META },
      matches_firmware: true,
      available_version: null,
    }),
  paramMetaDownload: vi.fn(),
}))

const FLOATS = new Set(['RTL_ALT_M', 'RTL_ALT', 'BATT_LOW_VOLT'])
function paramsResult(values: Record<string, number>): ParamResult {
  return {
    outcome: 'done',
    list: {
      system_id: 1,
      params: Object.entries(values).map(([name, value], index) => ({
        name,
        value,
        param_type: FLOATS.has(name) ? 'float' : 'int8',
        index,
        default_value: null,
      })),
      source: 'ftp',
      has_defaults: false,
      revision: 0,
      duration_ms: 10,
    },
  }
}

function setVehicle(v: VehicleInfo | null) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
}

const mounted: VueWrapper[] = []
/** Mounts a page, then connects a vehicle whose list is `values` (or never arrives). */
async function mountPage(
  page: Parameters<typeof mountWithApp>[0],
  values: Record<string, number> | null,
  patch: Partial<VehicleInfo> = {},
) {
  download.mockImplementation(() => (values ? Promise.resolve(paramsResult(values)) : new Promise(() => {})))
  const wrapper = mountWithApp(page, { attachTo: document.body })
  mounted.push(wrapper)
  setVehicle(vehicle(patch))
  await flushPromises()
  return wrapper
}

async function type(wrapper: VueWrapper, name: string, text: string) {
  const field = wrapper.get<HTMLInputElement>(
    `[data-testid="param-field-${name}"] [data-testid="param-value"]`,
  )
  field.element.focus()
  await field.setValue(text)
  await flushPromises()
  return field
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
  download.mockReset()
  paramsSet.mockReset()
  paramsSet.mockImplementation((_id, name, value) =>
    Promise.resolve({
      outcome: 'done',
      param: { name, value, param_type: 'int8', index: 0, default_value: null },
    }),
  )
})
afterEach(() => {
  mounted.splice(0).forEach((w) => w.unmount())
  vi.useRealTimers()
  document.body.innerHTML = ''
})

describe('ParamsReady', () => {
  it('says why there are no settings: no vehicle, reading, failed with a retry', async () => {
    const empty = mountWithApp(OtherPage)
    mounted.push(empty)
    expect(empty.find('[data-testid="params-ready-noVehicle"]').exists()).toBe(true)

    const reading = await mountPage(OtherPage, null)
    expect(reading.find('[data-testid="params-ready-reading"]').exists()).toBe(true)
    expect(download).toHaveBeenCalledTimes(1)

    mounted.splice(0).forEach((w) => w.unmount())
    download.mockReset()
    download.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'no_reply' } })
    const failed = mountWithApp(OtherPage)
    mounted.push(failed)
    setVehicle(vehicle())
    await flushPromises()
    expect(failed.find('[data-testid="params-ready-failed"]').exists()).toBe(true)
    download.mockResolvedValueOnce(paramsResult({ RTL_ALT_M: 15 }))
    await failed.get('[data-testid="params-ready-retry"]').trigger('click')
    await flushPromises()
    expect(failed.find('[data-testid="param-field-RTL_ALT_M"]').exists()).toBe(true)
  })
})

describe('ParamField', () => {
  it('hides parameters the vehicle lacks and shows an older name in their place', async () => {
    const wrapper = await mountPage(OtherPage, { RTL_ALT: 1500, BATT_FS_LOW_ACT: 2 })
    expect(wrapper.find('[data-testid="param-field-RTL_ALT"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="param-field-RTL_ALT_M"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="param-field-BATT_CAPACITY"]').exists()).toBe(false)
  })

  it('says what a failsafe action does, following the draft', async () => {
    const wrapper = await mountPage(OtherPage, { BATT_FS_LOW_ACT: 2 }, { armed: true })
    const row = () => wrapper.get('[data-testid="param-field-BATT_FS_LOW_ACT"]')
    expect(row().get('[data-testid="param-field-effect"]').text()).toContain('Returns to launch')
    await type(wrapper, 'BATT_FS_LOW_ACT', '1')
    expect(row().get('[data-testid="param-field-effect"]').text()).toContain('Lands where it is')
  })

  it('writes a disarmed edit on Enter through the one write path', async () => {
    const wrapper = await mountPage(OtherPage, { RTL_ALT_M: 15 })
    const field = await type(wrapper, 'RTL_ALT_M', '25')
    await field.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(paramsSet).toHaveBeenCalledWith(1, 'RTL_ALT_M', 25)
  })

  it('needs the hold while armed', async () => {
    const wrapper = await mountPage(OtherPage, { RTL_ALT_M: 15 }, { armed: true })
    const field = await type(wrapper, 'RTL_ALT_M', '25')
    await field.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(paramsSet).not.toHaveBeenCalled()
    const hold = wrapper.get('[data-testid="param-write-hold"]')
    await hold.trigger('pointerdown')
    vi.advanceTimersByTime(1600)
    await flushPromises()
    expect(paramsSet).toHaveBeenCalledWith(1, 'RTL_ALT_M', 25)
  })
})

describe('FrameTypePage', () => {
  it('makes a draft from a card and writes it only from the row', async () => {
    const wrapper = await mountPage(FrameTypePage, { FRAME_CLASS: 1, FRAME_TYPE: 1 })
    expect(wrapper.find('[data-testid="frame-class-0"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="frame-class-1"]').attributes('aria-checked')).toBe('true')

    await wrapper.get('[data-testid="frame-class-2"]').trigger('click')
    await flushPromises()
    expect(wrapper.get('[data-testid="frame-class-2"]').attributes('aria-checked')).toBe('true')
    expect(wrapper.get('[data-testid="frame-class-2"]').text()).toContain('New')
    expect(wrapper.get('[data-testid="frame-class-1"]').text()).toContain('Current')
    expect(paramsSet).not.toHaveBeenCalled()

    const row = wrapper.get('[data-testid="param-field-FRAME_CLASS"]')
    await row.get('[data-testid="param-write"]').trigger('click')
    await flushPromises()
    expect(paramsSet).toHaveBeenCalledWith(1, 'FRAME_CLASS', 2)
  })

  it('is one tab stop whose arrow keys move the pick', async () => {
    const wrapper = await mountPage(FrameTypePage, { FRAME_CLASS: 1, FRAME_TYPE: 1 })
    const card = (v: number) => wrapper.get(`[data-testid="frame-class-${v}"]`)
    expect(card(1).attributes('tabindex')).toBe('0')
    expect(card(2).attributes('tabindex')).toBe('-1')
    await card(1).trigger('keydown', { key: 'ArrowRight' })
    await flushPromises()
    expect(card(2).attributes('aria-checked')).toBe('true')
    expect(card(2).attributes('tabindex')).toBe('0')
    expect(card(2).attributes('aria-label')).toBe('Hexa')
    expect(paramsSet).not.toHaveBeenCalled()
  })

  it('never writes a card pick when focus only passes through the field', async () => {
    const wrapper = await mountPage(FrameTypePage, { FRAME_CLASS: 1, FRAME_TYPE: 1 })
    await wrapper.get('[data-testid="frame-class-2"]').trigger('click')
    await flushPromises()
    const field = wrapper.get('[data-testid="param-field-FRAME_CLASS"] [data-testid="param-value"]')
    await field.trigger('focus')
    await field.trigger('keydown', { key: 'Enter' })
    await field.trigger('blur')
    await flushPromises()
    expect(paramsSet).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="param-field-FRAME_CLASS"] [data-testid="param-write"]').exists()).toBe(
      true,
    )
  })

  it('hides the frame type for a class that has none', async () => {
    const wrapper = await mountPage(FrameTypePage, { FRAME_CLASS: 1, FRAME_TYPE: 1 })
    expect(wrapper.find('[data-testid="param-field-FRAME_TYPE"]').exists()).toBe(true)
    await wrapper.get('[data-testid="frame-class-7"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="param-field-FRAME_TYPE"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="frame-no-type"]').text()).toContain('Tri')
  })
})

describe('EkfPage', () => {
  it('shows one source set at a time and EKF2 only while it is selected', async () => {
    const values = { AHRS_EKF_TYPE: 3, EK3_SRC1_POSXY: 3, EK3_SRC2_POSXY: 0, EK2_ENABLE: 0 }
    const wrapper = await mountPage(EkfPage, values)
    expect(wrapper.find('[data-testid="param-field-EK3_SRC1_POSXY"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="param-field-EK3_SRC2_POSXY"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="ekf2"]').exists()).toBe(false)

    const set2 = wrapper.findAll('[data-testid="ekf-sources"] button').find((b) => b.text() === 'Set 2')
    await set2?.trigger('mousedown')
    await set2?.trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="param-field-EK3_SRC2_POSXY"]').exists()).toBe(true)

    await type(wrapper, 'AHRS_EKF_TYPE', '2')
    expect(wrapper.find('[data-testid="ekf2"]').exists()).toBe(true)
  })
})

describe('PortsPage', () => {
  it('numbers MAVLink channels by port order and shows unused ports after the others', async () => {
    const wrapper = await mountPage(PortsPage, {
      SERIAL0_PROTOCOL: 2,
      SERIAL1_PROTOCOL: -1,
      SERIAL2_PROTOCOL: 2,
      SERIAL3_PROTOCOL: 5,
      MAV1_OPTIONS: 0,
      MAV2_OPTIONS: 0,
    })
    expect(wrapper.get('[data-testid="port-0"]').text()).toContain('Serial 0 (USB)')
    expect(wrapper.find('[data-testid="port-0"] [data-testid="param-field-MAV1_OPTIONS"]').exists()).toBe(
      true,
    )
    expect(wrapper.find('[data-testid="port-1"] [data-testid="param-field-MAV2_OPTIONS"]').exists()).toBe(
      false,
    )
    expect(wrapper.find('[data-testid="port-2"] [data-testid="param-field-MAV2_OPTIONS"]').exists()).toBe(
      true,
    )
    expect(wrapper.findAll('[data-testid^="port-"]').map((p) => p.attributes('data-testid'))).toEqual([
      'port-0',
      'port-2',
      'port-3',
      'port-1',
    ])
    expect(wrapper.find('[data-testid="port-1"] [data-testid="param-field-SERIAL1_PROTOCOL"]').exists()).toBe(
      true,
    )
  })
})

describe('RcInputPage', () => {
  const RC_PARAMS = {
    RCMAP_ROLL: 1,
    RCMAP_PITCH: 2,
    RCMAP_THROTTLE: 3,
    RCMAP_YAW: 4,
    FLTMODE_CH: 5,
    FLTMODE3: 5,
    RC1_MIN: 1100,
    RC1_TRIM: 1500,
    RC1_MAX: 1900,
    RC2_MIN: 1000,
    RC2_REVERSED: 1,
    RC7_OPTION: 153,
    RC8_OPTION: 0,
  }
  const rc = (channels_us: number[]) =>
    telemetry({ rc: { channels_us, rssi_pct: null, maybe_old: false, age_ms: 100 } })
  /** Sends one `RC_CHANNELS` sample to the vehicle in the store. */
  async function sample(channels_us: number[], patch: Partial<VehicleInfo> = {}) {
    setVehicle(vehicle({ telemetry: rc(channels_us), ...patch }))
    await flushPromises()
  }

  it('draws live channels with roles and picks the channel whose settings show', async () => {
    const wrapper = await mountPage(RcInputPage, RC_PARAMS, {
      telemetry: rc([1500, 1500, 1000, 1500, 1400, 0]),
    })
    const rows = wrapper.findAll('[data-channel]')
    expect(rows).toHaveLength(6)
    expect(rows[2]!.text()).toContain('Throttle')
    expect(rows[0]!.get('[data-testid="rc-value"]').text()).toBe('1500 µs')
    expect(rows[5]!.get('[data-testid="rc-value"]').text()).toBe('—')
    expect(wrapper.get('[data-testid="rc-rssi-value"]').text()).toBe('—')
    expect(wrapper.find('[data-testid="param-field-RC1_MIN"]').exists()).toBe(true)

    await rows[1]!.trigger('click')
    expect(wrapper.get('[data-testid="rc-channel"]').text()).toContain('Channel 2')
    expect(wrapper.find('[data-testid="param-field-RC2_REVERSED"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="param-field-RC1_MIN"]').exists()).toBe(false)
  })

  it('marks channels that may be from before the radio was lost', async () => {
    const at = (maybe_old: boolean) =>
      vehicle({
        telemetry: telemetry({ rc: { channels_us: [1500], rssi_pct: null, maybe_old, age_ms: 100 } }),
      })
    const wrapper = await mountPage(RcInputPage, RC_PARAMS, at(false))
    const rows = () => wrapper.get('[data-testid="rc-rows"]')
    expect(rows().classes()).not.toContain('opacity-60')
    expect(wrapper.find('[data-testid="rc-maybe-old"]').exists()).toBe(false)

    setVehicle(at(true))
    await flushPromises()
    expect(rows().classes()).toContain('opacity-60')
    expect(wrapper.get('[data-testid="rc-maybe-old"]').text()).toBe(en.fc.rc.maybeOldHint)
    expect(wrapper.text()).toContain(en.fc.rc.maybeOld)
  })

  it('shows the last signal strength as old when the link is lost', async () => {
    const at = (stale: boolean, age_ms: number) =>
      vehicle({
        stale,
        telemetry: telemetry({ rc: { channels_us: [1500], rssi_pct: 97, maybe_old: false, age_ms } }),
      })
    const wrapper = await mountPage(RcInputPage, RC_PARAMS, at(false, 100))
    const value = () => wrapper.get('[data-testid="rc-rssi-value"]')
    const note = () => wrapper.get('[data-testid="rc-rssi-stale"]')
    expect(value().text()).toBe('97 %')
    expect(value().classes()).not.toContain('opacity-55')
    expect(note().classes()).toContain('invisible')

    setVehicle(at(true, 60_000))
    await flushPromises()
    expect(value().classes()).toContain('opacity-55')
    expect(note().classes()).not.toContain('invisible')
  })

  it('marks the flight mode the switch selects and warns about motor switches', async () => {
    const wrapper = await mountPage(RcInputPage, RC_PARAMS, {
      telemetry: rc([1500, 1500, 1000, 1500, 1400]),
    })
    const slot = wrapper.get('[data-testid="param-field-FLTMODE3"]')
    expect(slot.attributes('data-active')).toBe('true')
    expect(slot.text()).toContain('Position 3')
    expect(slot.get('[data-testid="param-field-mark"]').attributes('aria-label')).toBe(
      'The switch is in this position',
    )
    expect(wrapper.findAll('[data-testid="param-field-mark"]')).toHaveLength(1)
    expect(
      wrapper.find('[data-testid="modes-channel"] [data-testid="param-field-FLTMODE_CH"]').exists(),
    ).toBe(true)
    const arm = wrapper.get('[data-testid="param-field-RC7_OPTION"] [data-testid="param-field-effect"]')
    expect(arm.text()).toContain('arms and disarms')
    expect(
      wrapper.get('[data-testid="param-field-RC8_OPTION"] [data-testid="param-field-effect"]').text(),
    ).toBe('')
  })

  it('calibrates only after a review, and writes the reviewed values one by one', async () => {
    const wrapper = await mountPage(RcInputPage, RC_PARAMS, { telemetry: rc([1500, 1500, 1000]) })
    await wrapper.get('[data-testid="rc-cal-start"]').trigger('click')
    expect(wrapper.find('[data-testid="rc-cal-steps"]').exists()).toBe(true)
    await sample([1000, 1500, 1000])
    await sample([2000, 1500, 1000])
    await sample([1500, 1500, 1000])
    expect(wrapper.findAll('[data-testid="rc-seen"]').length).toBeGreaterThan(0)
    await wrapper.get('[data-testid="rc-cal-finish"]').trigger('click')

    const review = wrapper.get('[data-testid="rc-cal-review"]')
    expect(review.text()).toContain('1100')
    expect(review.text()).toContain('2000')
    expect(review.text()).toContain('channels 2, 3')
    expect(paramsSet).not.toHaveBeenCalled()
    // The fields beside the review are read-only until it is written or discarded.
    expect(
      wrapper.get('[data-testid="param-field-RC1_MIN"] [data-testid="param-value"]').attributes('disabled'),
    ).toBeUndefined()
    await type(wrapper, 'RC1_MIN', '1200')
    await wrapper
      .get('[data-testid="param-field-RC1_MIN"] [data-testid="param-value"]')
      .trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(paramsSet).not.toHaveBeenCalled()
    await wrapper.get('[data-testid="param-field-RC1_MIN"] [data-testid="param-cancel"]').trigger('click')

    await wrapper.get('[data-testid="rc-cal-write"]').trigger('click')
    await flushPromises()
    expect(paramsSet.mock.calls).toEqual([
      [1, 'RC1_MIN', 1000],
      [1, 'RC1_MAX', 2000],
    ])
    expect(wrapper.find('[data-testid="rc-cal-review"]').exists()).toBe(false)
  })

  it('cannot calibrate while armed, and arming ends a capture unwritten', async () => {
    const armed = await mountPage(RcInputPage, RC_PARAMS, { telemetry: rc([1500]), armed: true })
    expect(armed.get('[data-testid="rc-cal-start"]').attributes('disabled')).toBeDefined()
    expect(armed.get('[data-testid="rc-cal-blocked"]').text()).toContain('Disarm')
    mounted.splice(0).forEach((w) => w.unmount())

    const wrapper = await mountPage(RcInputPage, RC_PARAMS, { telemetry: rc([1500]) })
    await wrapper.get('[data-testid="rc-cal-start"]').trigger('click')
    await sample([1000])
    await sample([2000], { armed: true })
    expect(wrapper.find('[data-testid="rc-cal-steps"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="rc-cal-finish"]').exists()).toBe(false)
    expect(paramsSet).not.toHaveBeenCalled()
  })
})
