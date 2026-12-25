import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { emptySnapshot, type ActionRequest, type ActionResult, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMeta, ParamMetaResult, ParamResult } from '@/services/paramsApi'
import { link, telemetry, vehicle, showFirstActive } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import MotorsPage from './MotorsPage.vue'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
const setPageStreams = vi.fn<(systemId: number, group: string, enabled: boolean) => Promise<void>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
  setPageStreams: (systemId: number, group: string, enabled: boolean) =>
    setPageStreams(systemId, group, enabled),
}))

const meta = (name: string, options: Record<number, string> = {}): ParamMeta => ({
  name,
  display_name: name,
  description: '',
  units: null,
  unit_text: null,
  min: null,
  max: null,
  increment: null,
  options: Object.entries(options).map(([value, label]) => ({ value: Number(value), label })),
  bits: [],
  reboot_required: false,
  read_only: false,
  advanced: false,
})
const FUNCTIONS = { 0: 'Disabled', 33: 'Motor1', 34: 'Motor2', 35: 'Motor3', 36: 'Motor4' }
const META: ParamMeta[] = [
  meta('MOT_PWM_TYPE', { 0: 'Normal', 6: 'DShot600' }),
  ...Array.from({ length: 16 }, (_, i) => meta(`SERVO${i + 1}_FUNCTION`, FUNCTIONS)),
]

const download = vi.fn<(id: number) => Promise<ParamResult>>()
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsSet: vi.fn(),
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

const VALUES: Record<string, number> = {
  FRAME_CLASS: 1,
  FRAME_TYPE: 1,
  MOT_PWM_TYPE: 0,
  SERVO1_FUNCTION: 33,
  SERVO2_FUNCTION: 34,
  SERVO3_FUNCTION: 35,
  SERVO4_FUNCTION: 36,
  SERVO5_FUNCTION: 0,
  SERVO1_MIN: 1000,
  SERVO1_MAX: 2000,
  SERVO1_TRIM: 1500,
}
function paramsResult(values: Record<string, number>): ParamResult {
  return {
    outcome: 'done',
    list: {
      system_id: 1,
      params: Object.entries(values).map(([name, value], index) => ({
        name,
        value,
        param_type: 'int16',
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

const outputs = (us: (number | null)[]) => ({
  outputs_us: [...us, ...Array<null>(16 - us.length).fill(null)],
  age_ms: 50,
})
function setVehicle(v: VehicleInfo | null) {
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
}
const live = (patch: Partial<VehicleInfo> = {}) =>
  vehicle({ telemetry: telemetry({ servo: outputs([1000, 1000, 1000, 1000]) }), ...patch })

const mounted: VueWrapper[] = []
async function mountPage(values: Record<string, number> = VALUES) {
  download.mockResolvedValue(paramsResult(values))
  const wrapper = mountWithApp(MotorsPage, { attachTo: document.body })
  mounted.push(wrapper)
  setVehicle(live())
  await flushPromises()
  return wrapper
}

async function unlock(wrapper: VueWrapper) {
  await wrapper.get('[data-testid="motor-test-enable"]').setValue(true)
  await wrapper.get('[data-testid="motor-test-props"]').setValue(true)
  await flushPromises()
}
const slider = (wrapper: VueWrapper, name: string) =>
  wrapper.get(`[data-testid="motor-slider-${name}"] [role="slider"]`)
const value = (wrapper: VueWrapper, name: string) =>
  wrapper.get(`[data-testid="motor-slider-${name}"] [data-testid="motor-slider-value"]`).text()
async function press(wrapper: VueWrapper, name: string, key: string, times = 1) {
  for (let i = 0; i < times; i += 1) await slider(wrapper, name).trigger('keydown', { key })
  await flushPromises()
}
const isOff = (wrapper: VueWrapper, name: string) =>
  slider(wrapper, name).attributes('aria-disabled') === 'true'
const status = (wrapper: VueWrapper) => wrapper.get('[data-testid="motor-test-status"]').text()
const sentActions = () => vehicleAction.mock.calls.map(([request]) => request.action)
const STOP = { kind: 'motor_test_stop' }
function useFakeClock() {
  vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval', 'setTimeout', 'clearTimeout'] })
}
async function advance(ms: number) {
  await vi.advanceTimersByTimeAsync(ms)
  await flushPromises()
}

beforeEach(() => {
  vehicleAction.mockReset()
  vehicleAction.mockResolvedValue({ outcome: 'accepted' })
  setPageStreams.mockReset()
  setPageStreams.mockResolvedValue()
})
afterEach(() => {
  while (mounted.length) mounted.pop()?.unmount()
  vi.useRealTimers()
})

describe('MotorsPage', () => {
  it('holds the servo outputs while open and shows each output with its function', async () => {
    const wrapper = await mountPage()
    expect(setPageStreams).toHaveBeenCalledWith(1, 'outputs', true)
    const rows = wrapper.findAll('[data-testid="output-rows"] [role="radio"]')
    expect(rows).toHaveLength(16)
    expect(rows[0]!.get('[data-testid="output-function"]').text()).toBe('Motor1')
    expect(rows[0]!.get('[data-testid="output-value"]').text()).toBe('1000 µs')
    expect(rows[4]!.get('[data-testid="output-function"]').text()).toBe('Disabled')
    // Not driven: no number, never 0.
    expect(rows[4]!.get('[data-testid="output-value"]').text()).toBe('—')
    await rows[2]!.trigger('click')
    expect(wrapper.get('[data-testid="output-settings"] h2').text()).toBe('Output 3')
    wrapper.unmount()
    mounted.pop()
    await flushPromises()
    expect(setPageStreams).toHaveBeenLastCalledWith(1, 'outputs', false)
  })

  it('shows a slider per motor and one for all, locked until enabled with the propellers off', async () => {
    const wrapper = await mountPage()
    expect(wrapper.find('[data-testid="motor-diagram"]').exists()).toBe(true)
    expect(wrapper.findAll('[role="slider"]').map((s) => s.attributes('aria-label'))).toEqual([
      'All motors together',
      'Motor 1',
      'Motor 2',
      'Motor 3',
      'Motor 4',
    ])
    expect(isOff(wrapper, 'M1')).toBe(true)
    expect(status(wrapper)).toContain('Turn on the motor test')
    await press(wrapper, 'M1', 'ArrowUp')
    await wrapper.get('[data-testid="motor-test-enable"]').setValue(true)
    expect(isOff(wrapper, 'M1')).toBe(true)
    await wrapper.get('[data-testid="motor-test-props"]').setValue(true)
    expect(isOff(wrapper, 'M1')).toBe(false)
    expect(status(wrapper)).toContain('Ready')
    expect(vehicleAction).not.toHaveBeenCalled()
  })

  it('spins a motor while its slider is up, renewing it, until it is back at 0', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    // Motor 4 of the quad X is second in the test order (B).
    await press(wrapper, 'M4', 'ArrowUp')
    expect(sentActions()).toEqual([{ kind: 'motor_test_hold', motor: 2, count: 1, throttle_pct: 1 }])
    expect(value(wrapper, 'M4')).toBe('1%')
    expect(status(wrapper)).toContain('Motor 4 spinning at 1 %')
    // No time limit: renewed at least once a second for as long as it is up.
    vehicleAction.mockClear()
    await advance(20_000)
    expect(vehicleAction.mock.calls.length).toBeGreaterThan(40)
    expect(new Set(sentActions().map((a) => a.kind))).toEqual(new Set(['motor_test_update']))
    // A moved slider goes out within 100 ms.
    vehicleAction.mockClear()
    await press(wrapper, 'M4', 'PageUp')
    await advance(100)
    expect(sentActions()[0]).toEqual({ kind: 'motor_test_update', motor: 2, count: 1, throttle_pct: 11 })
    vehicleAction.mockClear()
    await press(wrapper, 'M4', 'Home')
    expect(sentActions()).toEqual([STOP])
    // The vehicle may still report the test's arm: off until it has not.
    expect(status(wrapper)).toBe('Stopping…')
    expect(isOff(wrapper, 'M4')).toBe(true)
    await advance(1700)
    expect(status(wrapper)).toContain('Ready')
    expect(sentActions()).toEqual([STOP])
  })

  it('holds one motor, or all of them together, and marks what spins', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp', 5)
    await press(wrapper, 'M2', 'ArrowUp', 3)
    expect([value(wrapper, 'M1'), value(wrapper, 'M2')]).toEqual(['0%', '3%'])
    expect(wrapper.findAll('[data-testid="motor-diagram"] .fill-accent.stroke-accent')).toHaveLength(1)
    await press(wrapper, 'all', 'ArrowUp', 2)
    expect([value(wrapper, 'M2'), value(wrapper, 'all')]).toEqual(['0%', '2%'])
    await advance(100)
    expect(sentActions().at(-1)).toEqual({ kind: 'motor_test_update', motor: 1, count: 4, throttle_pct: 2 })
    expect(sentActions()).not.toContainEqual(STOP)
    expect(status(wrapper)).toContain('All motors spinning at 2 %')
    expect(wrapper.findAll('[data-testid="motor-diagram"] .fill-accent.stroke-accent')).toHaveLength(4)
    // Esc stops the motors; it must not also close Settings.
    const outside = vi.fn()
    window.addEventListener('keydown', outside)
    await slider(wrapper, 'all').trigger('keydown', { key: 'Escape' })
    window.removeEventListener('keydown', outside)
    expect(outside).not.toHaveBeenCalled()
    expect(sentActions().at(-1)).toEqual(STOP)
    expect(value(wrapper, 'all')).toBe('0%')
  })

  it('moves by dragging the thumb, never by a tap on the track or the End key', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'End')
    const thumb = slider(wrapper, 'M1')
    const track = thumb.element.parentElement!
    Object.defineProperty(track, 'clientHeight', { value: 200 })
    track.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientY: 0 }))
    await flushPromises()
    expect(vehicleAction).not.toHaveBeenCalled()
    // Grabbing it changes nothing; 20 px of 200 is 10 %.
    await thumb.trigger('pointerdown', { button: 0, pointerId: 1, clientY: 300 })
    expect(value(wrapper, 'M1')).toBe('0%')
    await thumb.trigger('pointermove', { pointerId: 1, clientY: 280 })
    expect(value(wrapper, 'M1')).toBe('10%')
    // It stays where it is let go.
    await thumb.trigger('pointerup', { pointerId: 1, clientY: 280 })
    await thumb.trigger('pointermove', { pointerId: 1, clientY: 100 })
    expect(value(wrapper, 'M1')).toBe('10%')
  })

  it('warns above 20 % without moving the sliders', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    const warn = wrapper.get('[data-testid="motor-test-throttle-warn"]')
    await press(wrapper, 'M1', 'PageUp', 2)
    expect(warn.classes()).toContain('invisible')
    expect(warn.attributes('role')).toBeUndefined()
    await press(wrapper, 'M1', 'ArrowUp')
    expect(warn.text()).toContain('Above 20 %')
    expect(warn.classes()).not.toContain('invisible')
    expect(warn.attributes('role')).toBe('alert')
  })

  it('goes back to 0 when the vehicle ended the test, and a finger still down does not restart it', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    const thumb = slider(wrapper, 'M1')
    Object.defineProperty(thumb.element.parentElement!, 'clientHeight', { value: 200 })
    await thumb.trigger('pointerdown', { button: 0, pointerId: 1, clientY: 300 })
    await thumb.trigger('pointermove', { pointerId: 1, clientY: 280 })
    await flushPromises()
    vehicleAction.mockResolvedValue({ outcome: 'unavailable', reason: 'motor_test_ended' })
    await advance(300)
    expect(value(wrapper, 'M1')).toBe('0%')
    vehicleAction.mockClear()
    await advance(1700)
    expect(status(wrapper)).toContain('The test has ended')
    await thumb.trigger('pointermove', { pointerId: 1, clientY: 260 })
    await advance(1000)
    expect(vehicleAction).not.toHaveBeenCalled()
  })

  it('does not restart an ended test from a key that is still down', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    const repeat = () => slider(wrapper, 'M1').trigger('keydown', { key: 'PageUp', repeat: true })
    await press(wrapper, 'M1', 'PageUp')
    await repeat()
    expect(value(wrapper, 'M1')).toBe('20%')
    vehicleAction.mockResolvedValue({ outcome: 'unavailable', reason: 'motor_test_ended' })
    await advance(300)
    await repeat()
    await advance(1800)
    expect(isOff(wrapper, 'M1')).toBe(false)
    vehicleAction.mockClear()
    vehicleAction.mockResolvedValue({ outcome: 'accepted' })
    await repeat()
    await flushPromises()
    expect(vehicleAction).not.toHaveBeenCalled()
    // A new press starts it.
    await press(wrapper, 'M1', 'ArrowUp')
    expect(sentActions()[0]).toMatchObject({ kind: 'motor_test_hold', throttle_pct: 1 })
  })

  it('ignores a finger resting on one thumb once another slider is up', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    const thumb = slider(wrapper, 'M1')
    Object.defineProperty(thumb.element.parentElement!, 'clientHeight', { value: 200 })
    await thumb.trigger('pointerdown', { button: 0, pointerId: 1, clientY: 300 })
    await press(wrapper, 'M2', 'ArrowUp', 5)
    await thumb.trigger('pointermove', { pointerId: 1, clientY: 290 })
    expect([value(wrapper, 'M1'), value(wrapper, 'M2')]).toEqual(['0%', '5%'])
  })

  it('stops when the motors change under a held slider', async () => {
    const wrapper = await mountPage({ ...VALUES, FRAME_TYPE: 4 })
    await unlock(wrapper)
    await press(wrapper, 'all', 'ArrowUp')
    download.mockResolvedValue(paramsResult({ ...VALUES, FRAME_TYPE: 4, SERVO4_FUNCTION: 0 }))
    await useParamsStore().download()
    await flushPromises()
    expect(sentActions().at(-1)).toEqual(STOP)
    expect(value(wrapper, 'all')).toBe('0%')
  })

  it('goes back to 0 when the vehicle refuses the start', async () => {
    useFakeClock()
    vehicleAction.mockResolvedValue({ outcome: 'rejected', command: 'DO_MOTOR_TEST', result: 'failed' })
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    await advance(2000)
    expect(value(wrapper, 'M1')).toBe('0%')
    // The refusal has its own toast; the vehicle did not "end" anything.
    expect(status(wrapper)).toContain('Ready')
  })

  it('keeps Stop working until the motor cannot run any more', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    const button = wrapper.get('[data-testid="motor-test-stop"]')
    expect(button.attributes('disabled')).toBeDefined()
    await press(wrapper, 'M1', 'ArrowUp')
    setVehicle(live({ armed: true }))
    await flushPromises()
    // The core ended the hold: the vehicle's answers are lost.
    vehicleAction.mockResolvedValue({ outcome: 'unavailable', reason: 'motor_test_ended' })
    await advance(300)
    expect(value(wrapper, 'M1')).toBe('0%')
    vehicleAction.mockClear()
    await button.trigger('click')
    await button.trigger('click')
    expect(sentActions()).toEqual([STOP, STOP])
    setVehicle(live())
    await flushPromises()
    expect(button.attributes('disabled')).toBeDefined()
  })

  it('sends the stop again when the page closes before the motor surely stopped', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    await press(wrapper, 'M1', 'Home')
    vehicleAction.mockClear()
    wrapper.unmount()
    mounted.pop()
    expect(sentActions()).toEqual([STOP])
  })

  it('stops the tested vehicle again when another one becomes active while it settles', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    const tested = live({ armed: true })
    setVehicle(tested)
    await flushPromises()
    await press(wrapper, 'M1', 'Home')
    vehicleAction.mockClear()
    showFirstActive([live({ system_id: 2 }), tested])
    await flushPromises()
    expect(vehicleAction.mock.calls).toEqual([[{ system_id: 1, action: STOP }]])
  })

  it('stops when the page closes, the app is hidden or the test is locked', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    await wrapper.get('[data-testid="motor-test-props"]').setValue(false)
    expect(sentActions().at(-1)).toEqual(STOP)
    setVehicle(live({ armed: true }))
    await flushPromises()
    setVehicle(live())
    await flushPromises()

    await unlock(wrapper)
    vehicleAction.mockClear()
    await press(wrapper, 'M1', 'ArrowUp')
    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    document.dispatchEvent(new Event('visibilitychange'))
    hidden.mockRestore()
    expect(sentActions().at(-1)).toEqual(STOP)
    setVehicle(live({ armed: true }))
    await flushPromises()
    setVehicle(live())
    await flushPromises()

    vehicleAction.mockClear()
    await press(wrapper, 'M1', 'ArrowUp')
    wrapper.unmount()
    mounted.pop()
    expect(sentActions().at(-1)).toEqual(STOP)
  })

  it('says why when the core stops the test because the app is not in front', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    vehicleAction.mockResolvedValue({ outcome: 'unavailable', reason: 'not_in_front' })
    await advance(1700)
    expect(value(wrapper, 'M1')).toBe('0%')
    // Nothing starts again by itself.
    vehicleAction.mockClear()
    vehicleAction.mockResolvedValue({ outcome: 'accepted' })
    await advance(3000)
    expect(status(wrapper)).toContain('not the window in front')
    expect(sentActions()).toEqual([])
    await press(wrapper, 'M1', 'ArrowUp')
    expect(value(wrapper, 'M1')).toBe('1%')
    expect(status(wrapper)).not.toContain('not the window in front')
  })

  it('keeps going when the vehicle arms for the test, and locks when it arms otherwise', async () => {
    useFakeClock()
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    setVehicle(live({ armed: true }))
    await flushPromises()
    expect(value(wrapper, 'M1')).toBe('1%')
    await press(wrapper, 'M1', 'Home')
    expect(status(wrapper)).toBe('Stopping…')
    setVehicle(live())
    await flushPromises()
    expect(status(wrapper)).toContain('Ready')

    setVehicle(live({ armed: true }))
    await flushPromises()
    expect(status(wrapper)).toBe('Disarm the vehicle first.')
    setVehicle(live())
    await flushPromises()
    expect(status(wrapper)).toContain('Turn on the motor test')
  })

  it('locks and says so when the link drops during the test', async () => {
    const wrapper = await mountPage()
    await unlock(wrapper)
    await press(wrapper, 'M1', 'ArrowUp')
    setVehicle(live({ stale: true }))
    await flushPromises()
    expect(status(wrapper)).toContain('The link dropped during the test')
    expect(value(wrapper, 'M1')).toBe('0%')
    setVehicle(live())
    await flushPromises()
    expect(isOff(wrapper, 'M1')).toBe(true)
  })

  it('names the sliders by test letter for a frame it has no table for', async () => {
    const wrapper = await mountPage({ ...VALUES, FRAME_TYPE: 4 })
    expect(wrapper.find('[data-testid="motor-diagram"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="motor-no-diagram"]').text()).toContain('front right')
    expect(
      wrapper
        .findAll('[role="slider"]')
        .map((s) => s.attributes('aria-label'))
        .slice(1),
    ).toEqual(['Motor A', 'Motor B', 'Motor C', 'Motor D'])
  })
})
