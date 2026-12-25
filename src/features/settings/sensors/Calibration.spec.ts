import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { h, ref, unref, type Component, type Ref } from 'vue'
import { RouterView, createMemoryHistory, createRouter } from 'vue-router'
import {
  emptySnapshot,
  type AccelCalibration,
  type ActionRequest,
  type ActionResult,
  type VehicleInfo,
} from '@/services/gcsApi'
import type { ParamResult } from '@/services/paramsApi'
import { i18n } from '@/i18n'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import AccelCalibrationCard from './AccelCalibrationCard.vue'
import CalibrationLeaveGuard from './CalibrationLeaveGuard.vue'
import CompassCalibrationCard from './CompassCalibrationCard.vue'
import LevelCard from './LevelCard.vue'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
  setPageStreams: () => Promise.resolve(),
}))

let values: Record<string, number> = {}
const list = (): ParamResult => ({
  outcome: 'done',
  list: {
    system_id: 1,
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
})
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: () => Promise.resolve(list()),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

const accel = (patch: Partial<AccelCalibration>): Partial<VehicleInfo> => ({
  calibration: { accel: { stage: 'waiting', pose: 'level', age_ms: 200, ...patch }, compass: null },
})
type Compass = NonNullable<VehicleInfo['calibration']['compass']>
const compass = (patch: Partial<Compass>): Partial<VehicleInfo> => ({
  calibration: { accel: null, compass: { stage: 'running', compasses: [], age_ms: 200, ...patch } },
})
function setVehicle(patch: Partial<VehicleInfo> = {}) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle(patch)] }
}

const mounted: VueWrapper[] = []
async function mountCard(card: Component, patch: Partial<VehicleInfo> = {}) {
  const wrapper = mountWithApp(card, { attachTo: document.body })
  mounted.push(wrapper)
  setVehicle(patch)
  await flushPromises()
  return wrapper
}
const button = (wrapper: VueWrapper, id: string) => wrapper.get(`[data-testid="${id}"]`)
const isOff = (wrapper: VueWrapper, id: string) => button(wrapper, id).attributes('disabled') !== undefined
const status = (wrapper: VueWrapper) => wrapper.get('[data-testid="calibration-status"]').text()
const sent = () => vehicleAction.mock.calls.map(([request]) => request.action)
/** A button of the open dialog, which is teleported out of the wrapper. */
async function clickInDialog(text: string) {
  const found = [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find(
    (b) => b.textContent?.trim() === text,
  )
  expect(found, text).toBeDefined()
  found!.click()
  await flushPromises()
}

beforeEach(() => {
  vehicleAction.mockReset()
  vehicleAction.mockResolvedValue({ outcome: 'accepted' })
  values = {}
})
afterEach(() => {
  mounted.splice(0).forEach((w) => w.unmount())
  document.body.innerHTML = ''
})

describe('AccelCalibrationCard', () => {
  it('starts, then confirms the pose the vehicle asks for', async () => {
    const wrapper = await mountCard(AccelCalibrationCard)
    await button(wrapper, 'accel-start').trigger('click')
    expect(sent()).toEqual([{ kind: 'start_accel_calibration' }])
    setVehicle(accel({ pose: 'nose_down' }))
    await flushPromises()
    expect(status(wrapper)).toContain('nose straight down')
    expect(button(wrapper, 'pose-nose_down').attributes('aria-current')).toBe('step')
    await button(wrapper, 'accel-confirm').trigger('click')
    expect(sent()[1]).toEqual({ kind: 'confirm_accel_pose', pose: 'nose_down' })
  })

  it('takes no confirmation while the vehicle is measuring', async () => {
    const wrapper = await mountCard(AccelCalibrationCard, accel({ stage: 'sampling' }))
    expect(isOff(wrapper, 'accel-confirm')).toBe(true)
  })

  it('stops only by a confirmed reboot, because ArduPilot has no cancel', async () => {
    const wrapper = await mountCard(AccelCalibrationCard, accel({}))
    await button(wrapper, 'accel-stop').trigger('click')
    await flushPromises()
    expect(sent()).toEqual([])
    await clickInDialog('Go on calibrating')
    expect(sent()).toEqual([])
    await button(wrapper, 'accel-stop').trigger('click')
    await flushPromises()
    await clickInDialog(i18n.global.t('flight.action.reboot'))
    expect(sent()).toEqual([{ kind: 'reboot' }])
  })

  it('cannot start while armed, and offers a new start when the vehicle went silent', async () => {
    const wrapper = await mountCard(AccelCalibrationCard, { armed: true })
    expect(isOff(wrapper, 'accel-start')).toBe(true)
    expect(status(wrapper)).toContain('Disarm')
    setVehicle(accel({ age_ms: 11_000 }))
    await flushPromises()
    expect(status(wrapper)).toContain('stopped answering')
    expect(isOff(wrapper, 'accel-start')).toBe(false)
  })

  it('closes the stop dialog when the calibration ends or another vehicle takes over', async () => {
    const wrapper = await mountCard(AccelCalibrationCard, accel({}))
    const open = () => document.querySelector('[role="dialog"]') !== null
    for (const next of [accel({ stage: 'succeeded', pose: null }), { ...accel({}), system_id: 2 }]) {
      setVehicle(accel({}))
      await flushPromises()
      await button(wrapper, 'accel-stop').trigger('click')
      await flushPromises()
      expect(open()).toBe(true)
      setVehicle(next)
      await flushPromises()
      expect(open()).toBe(false)
    }
    expect(sent()).toEqual([])
  })

  it('does not call a start that is still unanswered silent', async () => {
    vehicleAction.mockReturnValue(new Promise(() => {}))
    const wrapper = await mountCard(AccelCalibrationCard)
    await button(wrapper, 'accel-start').trigger('click')
    setVehicle(accel({ stage: 'starting', pose: null, age_ms: 15_000 }))
    await flushPromises()
    expect(status(wrapper)).toContain('Keep the vehicle still')
  })

  it('offers a reboot after success and never sends it by itself', async () => {
    const wrapper = await mountCard(AccelCalibrationCard, accel({ stage: 'succeeded', pose: null }))
    expect(status(wrapper)).toContain('Reboot')
    expect(sent()).toEqual([])
    expect(isOff(wrapper, 'accel-reboot')).toBe(false)
  })
})

describe('LevelCard', () => {
  it('asks first, then shows the angles before and after', async () => {
    values = { AHRS_TRIM_X: 0, AHRS_TRIM_Y: 0.0349066 }
    const wrapper = await mountCard(LevelCard)
    await flushPromises()
    expect(button(wrapper, 'level-pitch').text()).toBe('2.00°')
    await button(wrapper, 'level-start').trigger('click')
    await flushPromises()
    expect(sent()).toEqual([])
    await clickInDialog('Set level')
    expect(sent()).toEqual([{ kind: 'calibrate_level' }])
    expect(button(wrapper, 'level-pitch').text()).toContain('was 2.00°')
  })

  it('keeps the angles as they were when the vehicle refuses', async () => {
    values = { AHRS_TRIM_X: 0, AHRS_TRIM_Y: 0 }
    vehicleAction.mockResolvedValue({ outcome: 'timed_out', command: 'PREFLIGHT_CALIBRATION' })
    const wrapper = await mountCard(LevelCard)
    await button(wrapper, 'level-start').trigger('click')
    await flushPromises()
    await clickInDialog('Set level')
    expect(wrapper.text()).not.toContain('was')
    expect(status(wrapper)).not.toContain('Stored')
  })

  it('does nothing if the vehicle armed while the dialog was open', async () => {
    const wrapper = await mountCard(LevelCard)
    await button(wrapper, 'level-start').trigger('click')
    await flushPromises()
    setVehicle({ armed: true })
    await clickInDialog('Set level')
    expect(sent()).toEqual([])
  })
})

describe('CompassCalibrationCard', () => {
  const result = {
    fitness_mgauss: 4.2,
    offsets_mgauss: [120, -80, 5] as [number, number, number],
    old_orientation: 0,
    new_orientation: 0,
  }
  const done = { index: 0, state: 'succeeded' as const, completion_pct: 99, result }

  it('shows the new offsets next to the stored ones and saves only on Save', async () => {
    values = { COMPASS_DEV_ID: 97539, COMPASS_OFS_X: 10, COMPASS_OFS_Y: 20, COMPASS_OFS_Z: 30 }
    const wrapper = await mountCard(CompassCalibrationCard, compass({ stage: 'review', compasses: [done] }))
    const row = button(wrapper, 'magcal-row-0').text()
    expect(row).toContain('10 / 20 / 30')
    expect(row).toContain('120 / -80 / 5')
    expect(row).toContain('4.2')
    expect(sent()).toEqual([])
    await button(wrapper, 'compass-save').trigger('click')
    expect(sent()).toEqual([{ kind: 'save_compass_calibration' }])
  })

  it('offers a new start, not Save, for results the vehicle no longer reports', async () => {
    values = { COMPASS_DEV_ID: 97539 }
    const old = compass({ stage: 'review', compasses: [done], age_ms: 6_000 })
    const wrapper = await mountCard(CompassCalibrationCard, old)
    expect(status(wrapper)).toContain('no longer reports')
    expect(wrapper.find('[data-testid="compass-save"]').exists()).toBe(false)
    await button(wrapper, 'compass-start').trigger('click')
    expect(sent()).toEqual([{ kind: 'start_compass_calibration' }])
  })

  it('discards without saving', async () => {
    const wrapper = await mountCard(CompassCalibrationCard, compass({ stage: 'review', compasses: [done] }))
    await button(wrapper, 'compass-discard').trigger('click')
    expect(sent()).toEqual([{ kind: 'cancel_compass_calibration' }])
  })

  it('says which compass failed, and that Save leaves it out', async () => {
    const failed = { index: 1, state: 'bad_radius' as const, completion_pct: 60, result: null }
    const wrapper = await mountCard(
      CompassCalibrationCard,
      compass({ stage: 'review', compasses: [done, failed] }),
    )
    expect(button(wrapper, 'magcal-row-1').text()).toContain('Field too weak or strong')
    expect(status(wrapper)).toContain('only those that did')
  })

  it('warns about an orientation the vehicle will not correct by itself', async () => {
    values = { COMPASS_DEV_ID: 1, COMPASS_EXTERNAL: 1, COMPASS_AUTO_ROT: 1 }
    const turned = { ...done, result: { ...result, new_orientation: 4 } }
    const review = compass({ stage: 'review', compasses: [turned] })
    const wrapper = await mountCard(CompassCalibrationCard, review)
    expect(button(wrapper, 'magcal-row-0').text()).toContain('it looks like 4')
  })

  it.each([
    ['passing', "won't arm before a reboot"],
    ['failing', "won't arm before a reboot"],
    ['checks_disabled', 'can still arm'],
    [null, 'Reboot the flight controller before you fly'],
  ] as const)('says what a stopped calibration means for arming (checks: %s)', async (prearm, text) => {
    const health = { load_pct: 20, unhealthy: [], sensors: [], prearm, age_ms: 100 }
    for (const stage of ['cancelled', 'failed'] as const) {
      const patch = { ...compass({ stage }), telemetry: telemetry({ health }) }
      const wrapper = await mountCard(CompassCalibrationCard, patch)
      expect(status(wrapper)).toContain(text)
    }
  })

  it('cannot start on a vehicle without a compass', async () => {
    values = { COMPASS_DEV_ID: 0 }
    const wrapper = await mountCard(CompassCalibrationCard)
    expect(isOff(wrapper, 'compass-start')).toBe(true)
    expect(wrapper.text()).toContain('no compass')
  })
})

describe('CalibrationLeaveGuard', () => {
  type Of = 'accel' | 'compass' | 'review' | null
  async function mountGuard(of: Of | Ref<Of>, patch: Partial<VehicleInfo>) {
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: { render: () => h(CalibrationLeaveGuard, { of: unref(of) }) } },
        { path: '/other', component: { render: () => h('p', 'other') } },
      ],
    })
    await router.push('/')
    const wrapper = mountWithApp(RouterView, { attachTo: document.body, global: { plugins: [router] } })
    mounted.push(wrapper)
    setVehicle(patch)
    await flushPromises()
    await router.push('/other')
    await flushPromises()
    return router
  }
  const dialog = () => document.querySelector('[role="dialog"]')

  it('does not leave after Stay, although the stop is accepted later', async () => {
    let accept: (result: ActionResult) => void = () => {}
    vehicleAction.mockReturnValue(new Promise((resolve) => (accept = resolve)))
    const router = await mountGuard('compass', compass({}))
    await clickInDialog('Stop and leave')
    await clickInDialog('Stay here')
    accept({ outcome: 'accepted' })
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/')
  })

  it('asks about the results when the run ends while the dialog is open', async () => {
    const of = ref<'compass' | 'review' | null>('compass')
    const router = await mountGuard(of, compass({}))
    of.value = 'review'
    await flushPromises()
    expect(dialog()?.textContent).toContain("isn't saved")
    of.value = null
    await flushPromises()
    expect(dialog()).toBeNull()
    expect(router.currentRoute.value.path).toBe('/')
    await router.push('/other')
    expect(router.currentRoute.value.path).toBe('/other')
  })

  it('asks before the page changes, and stays', async () => {
    const router = await mountGuard('compass', compass({}))
    expect(router.currentRoute.value.path).toBe('/')
    await clickInDialog('Stay here')
    expect(router.currentRoute.value.path).toBe('/')
    expect(sent()).toEqual([])
  })

  it('leaves the calibration running', async () => {
    const router = await mountGuard('accel', accel({}))
    await clickInDialog('Keep it running')
    expect(router.currentRoute.value.path).toBe('/other')
    expect(sent()).toEqual([])
  })

  it('stops a compass calibration with a cancel, an accelerometer one with a reboot', async () => {
    const first = await mountGuard('compass', compass({}))
    await clickInDialog('Stop and leave')
    expect(first.currentRoute.value.path).toBe('/other')
    const second = await mountGuard('accel', accel({}))
    await clickInDialog('Reboot and leave')
    expect(second.currentRoute.value.path).toBe('/other')
    expect(sent()).toEqual([{ kind: 'cancel_compass_calibration' }, { kind: 'reboot' }])
  })

  it('stays when the vehicle does not stop', async () => {
    vehicleAction.mockResolvedValue({ outcome: 'timed_out', command: 'DO_CANCEL_MAG_CAL' })
    const router = await mountGuard('review', compass({ stage: 'review' }))
    await clickInDialog('Discard and leave')
    expect(router.currentRoute.value.path).toBe('/')
  })
})
