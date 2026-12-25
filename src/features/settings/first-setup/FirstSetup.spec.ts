import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import type { Component } from 'vue'
import { createAppRouter } from '@/app/router'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMetaResult, ParamResult, ParamSetResult } from '@/services/paramsApi'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import { useSettingsStore } from '@/stores/settings'
import { gps, link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { SelectField } from '@/ui'
import AccelStep from './AccelStep.vue'
import BatteryStep from './BatteryStep.vue'
import CompassStep from './CompassStep.vue'
import FailsafesStep from './FailsafesStep.vue'
import FrameStep from './FrameStep.vue'
import ModesStep from './ModesStep.vue'
import MotorsStep from './MotorsStep.vue'
import OverviewPage from './OverviewPage.vue'
import QuickTuneStep from './QuickTuneStep.vue'
import ReadyStep from './ReadyStep.vue'
import ReceiverStep from './ReceiverStep.vue'
import { NEW_DRONE, READY_DRONE } from './testDrones'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number, held: boolean) => Promise<ParamSetResult>>()

vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  flightModes: () => Promise.resolve([]),
}))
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

const CHANNELS = [1500, 1500, 1000, 1500, 1000, 1000, 1000, 1000]
const rc = (channels_us = CHANNELS) => ({ channels_us, rssi_pct: 90, maybe_old: false, age_ms: 0 })
const LIVE = telemetry({ rc: rc(), gps: gps() })

function setVehicle(patch: Partial<VehicleInfo> = {}) {
  useGcsStore().snapshot = {
    ...emptySnapshot(),
    links: [link()],
    vehicles: [vehicle({ param_revision: 0, telemetry: LIVE, ...patch })],
  }
}

const mounted: VueWrapper[] = []
async function open(page: Component, values: Record<string, number>, patch: Partial<VehicleInfo> = {}) {
  download.mockImplementation((id) =>
    Promise.resolve({
      outcome: 'done',
      list: {
        system_id: id,
        params: Object.entries(values).map(([name, value], index) => ({
          name,
          value,
          param_type: 'float',
          index,
          default_value: null,
        })),
        source: 'ftp',
        has_defaults: false,
        revision: 0,
        duration_ms: 10,
      },
    }),
  )
  const router = createAppRouter()
  await router.push('/settings/first-setup/overview')
  const wrapper = mountWithApp(page, { attachTo: document.body, global: { plugins: [router] } })
  mounted.push(wrapper)
  setVehicle({ param_revision: null, ...patch })
  await flushPromises()
  setVehicle(patch)
  await flushPromises()
  return { wrapper, router }
}
const id = (name: string) => `[data-testid="${name}"]`
async function press(wrapper: VueWrapper, name: string) {
  await wrapper.get(id(name)).trigger('click')
  await flushPromises()
}
const sent = () => paramsSet.mock.calls.map(([, name, value]) => [name, value])
const state = (wrapper: VueWrapper, name: string) => wrapper.get(id(name)).attributes('data-state')

beforeEach(() => {
  paramsSet.mockReset()
  paramsSet.mockImplementation((_, name, value) =>
    Promise.resolve({
      outcome: 'done',
      param: { name, value, param_type: 'float', index: 0, default_value: null },
    }),
  )
})
afterEach(() => {
  mounted.splice(0).forEach((w) => w.unmount())
  document.body.innerHTML = ''
})

describe('first setup', () => {
  it.each([
    ['frame', FrameStep],
    ['accel', AccelStep],
    ['receiver', ReceiverStep],
    ['modes', ModesStep],
    ['motors', MotorsStep],
    ['battery', BatteryStep],
    ['failsafes', FailsafesStep],
    ['compass', CompassStep],
    ['ready', ReadyStep],
    ['quicktune', QuickTuneStep],
  ] as const)('opens the %s step on a new and on a finished drone, with every text', async (name, page) => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    for (const values of [NEW_DRONE, READY_DRONE]) {
      const { wrapper } = await open(page, values)
      expect(wrapper.find(id(`first-setup-${name}`)).exists()).toBe(true)
      expect(wrapper.text()).not.toContain('firstSetup.')
      expect(wrapper.text()).not.toContain('settings.tabs')
    }
    expect(warn.mock.calls.filter(([m]) => /intlify|Vue warn/.test(String(m)))).toEqual([])
    expect(paramsSet).not.toHaveBeenCalled()
  })

  it('leads from the overview to the first open step', async () => {
    const { wrapper, router } = await open(OverviewPage, NEW_DRONE)
    expect(state(wrapper, 'overview-frame')).toBe('todo')
    await press(wrapper, 'first-setup-continue')
    expect(router.currentRoute.value.params).toMatchObject({ category: 'first-setup', tab: 'frame' })
  })

  it.each([
    ['helicopter', { FRAME_CLASS: 6 }, {}],
    ['notCopter', {}, { class: 'plane' }],
  ] as const)('shows no steps for: %s', async (reason, values, patch) => {
    const { wrapper } = await open(OverviewPage, { ...READY_DRONE, ...values }, patch)
    expect(wrapper.find(id(`first-setup-${reason}`)).exists()).toBe(true)
    expect(wrapper.find(id('overview-frame')).exists()).toBe(false)
  })

  it('remembers a confirmation for this board until a value behind it changes', async () => {
    const { wrapper } = await open(FrameStep, READY_DRONE)
    expect(state(wrapper, 'check-frame')).toBe('check')
    await press(wrapper, 'confirm-frame')
    expect(state(wrapper, 'check-frame')).toBe('done')
    expect(useSettingsStore().settings.setup_confirmations).toEqual({
      '01ab': { frame: { values: { FRAME_CLASS: 1, FRAME_TYPE: 1 } } },
    })
    await useParamsStore().write('FRAME_TYPE', 0)
    await flushPromises()
    expect(state(wrapper, 'check-frame')).toBe('check')
  })

  it('keeps a confirmation out of the settings for a board without an ID', async () => {
    const { wrapper } = await open(FrameStep, READY_DRONE, { unique_id: null })
    await press(wrapper, 'confirm-frame')
    expect(state(wrapper, 'check-frame')).toBe('done')
    expect(useSettingsStore().settings.setup_confirmations).toEqual({})
    await press(wrapper, 'confirm-frame')
    expect(state(wrapper, 'check-frame')).toBe('check')
  })

  it('knows nothing while the drone is not heard', async () => {
    const { wrapper } = await open(FrameStep, READY_DRONE)
    setVehicle({ stale: true })
    await flushPromises()
    expect(wrapper.find(id('checks-unknown')).exists()).toBe(true)
    expect(wrapper.find(id('confirm-frame')).exists()).toBe(false)
  })

  it('says when a lost ground station really lands the drone', async () => {
    const byDefault = await open(FailsafesStep, { ...READY_DRONE, FS_OPTIONS: 16 })
    expect(byDefault.wrapper.get(id('failsafes-gcs')).text()).toContain('keeps flying')
    const always = await open(FailsafesStep, { ...READY_DRONE, FS_OPTIONS: 0 })
    expect(always.wrapper.get(id('failsafes-gcs')).text()).toContain('land in every mode')
  })

  it('names the modes in which an option keeps the drone flying', async () => {
    const { wrapper } = await open(FailsafesStep, { ...READY_DRONE, FS_OPTIONS: 7 })
    expect(wrapper.find(id('failsafes-flies-on')).exists()).toBe(true)
    expect(wrapper.text()).toContain('flies on in Auto, Guided and Follow')
    expect(wrapper.text()).not.toContain('firstSetup.')
    expect(wrapper.get(id('failsafes-gcs')).text()).toContain('flies on with its mission')
  })

  it('claims nothing from the old list while a restarted drone is read again', async () => {
    const { wrapper } = await open(FailsafesStep, READY_DRONE)
    expect(state(wrapper, 'check-failsafes')).toBe('done')
    setVehicle({ reboots: 1, starting: true })
    await flushPromises()
    expect(wrapper.find(id('checks-unknown')).exists()).toBe(true)
    let finish: (r: ParamResult) => void = () => {}
    download.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    setVehicle({ reboots: 1 })
    void useParamsStore().download()
    await flushPromises()
    expect(useParamsStore().busy).toBe(true)
    expect(wrapper.find(id('checks-unknown')).exists()).toBe(true)
    finish({ outcome: 'done', list: { ...useParamsStore().current!, revision: 0 } })
    await flushPromises()
    expect(state(wrapper, 'check-failsafes')).toBe('done')
  })

  it('claims nothing after a silence until it is known whether the drone restarted', async () => {
    const { wrapper } = await open(FailsafesStep, READY_DRONE)
    setVehicle({ restart_unknown: true })
    await flushPromises()
    expect(wrapper.find(id('checks-unknown')).exists()).toBe(true)
    setVehicle({ restart_unknown: false })
    await flushPromises()
    expect(state(wrapper, 'check-failsafes')).toBe('done')
    setVehicle({ restart_unknown: true })
    await flushPromises()
    setVehicle({ restart_unknown: false, reboots: 1, starting: true })
    await flushPromises()
    expect(wrapper.find(id('checks-unknown')).exists()).toBe(true)
  })

  it('writes the failsafes only after the review, and only the ticked ones', async () => {
    const { wrapper } = await open(FailsafesStep, {
      ...READY_DRONE,
      FS_THR_ENABLE: 1,
      FS_GCS_ENABLE: 0,
      BATT_FS_LOW_ACT: 0,
    })
    await press(wrapper, 'failsafes-open')
    expect(sent()).toEqual([])
    expect(useParamsStore().writeLock).toBe(true)
    await wrapper.get(`${id('failsafes-row-FS_GCS_ENABLE')} input`).setValue(false)
    await press(wrapper, 'failsafes-write')
    expect(sent()).toEqual([
      ['FS_THR_ENABLE', 3],
      ['BATT_FS_LOW_ACT', 1],
    ])
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('offers unticked to land in every mode when the app is lost, keeping the other options', async () => {
    const { wrapper } = await open(FailsafesStep, { ...READY_DRONE, FS_THR_ENABLE: 1, FS_OPTIONS: 24 })
    await press(wrapper, 'failsafes-open')
    const box = wrapper.get<HTMLInputElement>(`${id('failsafes-row-FS_OPTIONS')} input`)
    expect(box.element.checked).toBe(false)
    await box.setValue(true)
    await press(wrapper, 'failsafes-write')
    expect(sent()).toEqual([
      ['FS_THR_ENABLE', 3],
      ['FS_OPTIONS', 8],
    ])
  })

  it('offers unticked to clear the options that make the drone fly on', async () => {
    const { wrapper } = await open(FailsafesStep, { ...READY_DRONE, FS_OPTIONS: 23 })
    expect(wrapper.text()).not.toContain('To land in every mode')
    await press(wrapper, 'failsafes-open')
    const box = wrapper.get<HTMLInputElement>(`${id('failsafes-row-FS_OPTIONS')} input`)
    expect(box.element.checked).toBe(false)
    expect(wrapper.get(id('failsafes-write')).attributes('disabled')).toBeDefined()
    await box.setValue(true)
    await press(wrapper, 'failsafes-write')
    expect(sent()).toEqual([['FS_OPTIONS', 16]])
    expect(wrapper.find(id('failsafes-written')).exists()).toBe(true)
    expect(wrapper.find(id('failsafes-flies-on')).exists()).toBe(false)
    expect(state(wrapper, 'check-failsafes')).toBe('done')
    expect(wrapper.get(id('failsafes-gcs')).text()).toContain('To land in every mode')
  })

  it('stops at the first failure and keeps the rest open', async () => {
    const { wrapper } = await open(FailsafesStep, { ...READY_DRONE, FS_THR_ENABLE: 1, BATT_FS_LOW_ACT: 0 })
    paramsSet.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'no_link' } })
    await press(wrapper, 'failsafes-open')
    await press(wrapper, 'failsafes-write')
    expect(sent()).toEqual([['FS_THR_ENABLE', 3]])
    expect(wrapper.find(id('failsafes-failed')).exists()).toBe(true)
    expect(wrapper.find(id('failsafes-row-BATT_FS_LOW_ACT')).exists()).toBe(true)
  })

  it('writes nothing to an armed drone', async () => {
    const { wrapper } = await open(FailsafesStep, { ...READY_DRONE, FS_THR_ENABLE: 1 })
    await press(wrapper, 'failsafes-open')
    setVehicle({ armed: true })
    await flushPromises()
    expect(wrapper.find(id('failsafes-write')).exists()).toBe(false)
    expect(wrapper.get(id('failsafes-open')).attributes('disabled')).toBeDefined()
  })

  it('finds the arm switch by moving it, then writes its function', async () => {
    const { wrapper } = await open(ModesStep, READY_DRONE)
    await press(wrapper, 'switch-arm-find')
    // A stick (channel 1) moves too; it is never taken.
    setVehicle({ telemetry: { ...LIVE, rc: rc([2000, 1500, 1000, 1500, 1000, 2000, 1000, 1000]) } })
    await flushPromises()
    expect(wrapper.get(id('switch-arm-position')).text()).toBe('High')
    await press(wrapper, 'switches-open')
    await press(wrapper, 'switches-write')
    expect(sent()).toEqual([
      ['RC6_OPTION', 153],
      ['RC7_OPTION', 0],
    ])
  })

  it('warns before it changes a port that may carry the connection', async () => {
    const { wrapper } = await open(ReceiverStep, NEW_DRONE)
    const [type, port] = wrapper.findAllComponents(SelectField)
    type!.vm.$emit('update:modelValue', 'elrs_mavlink')
    port!.vm.$emit('update:modelValue', '1')
    await flushPromises()
    expect(wrapper.find(id('receiver-own-link')).exists()).toBe(true)
    await press(wrapper, 'receiver-open')
    await press(wrapper, 'receiver-write')
    expect(sent()).toEqual([
      ['SERIAL1_BAUD', 460],
      ['RSSI_TYPE', 5],
    ])
  })

  it('shows the ESC calibration for PWM only', async () => {
    const pwm = await open(MotorsStep, { ...READY_DRONE, MOT_PWM_TYPE: 0 })
    expect(pwm.wrapper.find(id('esc-calibration')).exists()).toBe(true)
    const dshot = await open(MotorsStep, READY_DRONE)
    expect(dshot.wrapper.find(id('esc-calibration')).exists()).toBe(false)
    const can = await open(MotorsStep, { ...READY_DRONE, MOT_PWM_TYPE: 0, CAN_D1_UC_ESC_BM: 15 })
    expect(can.wrapper.find(id('esc-calibration')).exists()).toBe(false)
  })

  it('asks for a motor stop switch before the motor test, and helps with frames without mapping', async () => {
    const { wrapper } = await open(MotorsStep, { ...READY_DRONE, RC8_OPTION: 0, FRAME_CLASS: 7 })
    expect(wrapper.find(id('motors-no-stop')).exists()).toBe(true)
    expect(wrapper.get(id('motors-by-hand')).text()).toContain('tricopter')
  })

  it('names other ways to tune when the firmware has no scripting', async () => {
    const { wrapper } = await open(QuickTuneStep, READY_DRONE)
    expect(state(wrapper, 'check-script')).toBe('absent')
    expect(wrapper.find(id('quicktune-other')).exists()).toBe(true)
    expect(wrapper.find(id('quicktune-install')).exists()).toBe(false)
  })

  it('shows what each switch position does, and writes the switch after a review', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const { wrapper } = await open(QuickTuneStep, {
      ...READY_DRONE,
      SCR_ENABLE: 1,
      QUIK_ENABLE: 1,
      QUIK_OPTIONS: 0,
      QUIK_AUTO_SAVE: 0,
      QUIK_RC_FUNC: 300,
    })
    expect(wrapper.text()).not.toMatch(/quicktune\.|firstSetup\./)
    expect(wrapper.find(id('quicktune-no-abort')).exists()).toBe(true)
    await press(wrapper, 'switch-tune-find')
    // The arm switch (7) moves further, but it has another function.
    setVehicle({
      telemetry: telemetry({ rc: rc([1500, 1500, 1000, 1500, 1000, 1500, 2000, 1000]), gps: gps() }),
    })
    await flushPromises()
    expect(wrapper.get(id('tune-position-middle')).attributes('data-now')).toBe('true')
    await press(wrapper, 'quicktune-switch-open')
    await press(wrapper, 'quicktune-switch-write')
    expect(sent()).toEqual([['RC6_OPTION', 300]])
    expect(warn.mock.calls.filter(([m]) => /intlify|Vue warn/.test(String(m)))).toEqual([])
  })

  it('downloads nothing before the pilot agrees', async () => {
    const { wrapper } = await open(QuickTuneStep, { ...READY_DRONE, SCR_ENABLE: 0 })
    // Outside the app there is no known firmware, so there is nothing to download.
    expect(wrapper.find(id('quicktune-none')).exists()).toBe(true)
    expect(wrapper.get(id('quicktune-start')).attributes('disabled')).toBeDefined()
    expect(sent()).toEqual([])
  })
})
