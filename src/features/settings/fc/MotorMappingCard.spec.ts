import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { emptySnapshot, type ActionRequest, type ActionResult, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMeta, ParamMetaResult, ParamResult, ParamSetResult } from '@/services/paramsApi'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import MotorsPage from './MotorsPage.vue'
import { motorLayout, motorOfFunction, testLetter } from './motorLayout'

/**
 * The guided mapping against a simulated frame: `wired` says which place
 * each output's motor really sits at, and the "pilot" answers what that
 * frame would show for the test order the page asked for.
 */
const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
  setPageStreams: () => Promise.resolve(),
}))
/** The store learns from this that the reversal needs a reboot. */
const META: ParamMeta[] = [
  {
    name: 'SERVO_BLH_RVMASK',
    display_name: 'Reversed',
    description: '',
    units: null,
    unit_text: null,
    min: null,
    max: null,
    increment: null,
    options: [],
    bits: [],
    reboot_required: true,
    read_only: false,
    advanced: false,
  },
]
const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number) => Promise<ParamSetResult>>()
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

const QUAD_X = motorLayout(1, 1)!
const GOOD: Record<string, number> = {
  FRAME_CLASS: 1,
  FRAME_TYPE: 1,
  MOT_PWM_TYPE: 0,
  SERVO1_FUNCTION: 33,
  SERVO2_FUNCTION: 34,
  SERVO3_FUNCTION: 35,
  SERVO4_FUNCTION: 36,
}
/** What the simulated vehicle holds. */
let values: Record<string, number> = {}
const paramOf = (name: string, value: number) => ({
  name,
  value,
  param_type: 'int32' as const,
  index: 0,
  default_value: null,
})

function setVehicle(patch: Partial<VehicleInfo> = {}) {
  useGcsStore().snapshot = {
    ...emptySnapshot(),
    links: [link()],
    vehicles: [vehicle({ telemetry: telemetry(), ...patch })],
  }
}

const mounted: VueWrapper[] = []
const get = (w: VueWrapper, id: string) => w.get<HTMLButtonElement>(`[data-testid="motor-mapping-${id}"]`)
const has = (w: VueWrapper, id: string) => w.find(`[data-testid="motor-mapping-${id}"]`).exists()
const sent = () => vehicleAction.mock.calls.map(([r]) => r.action)
async function advance(ms: number) {
  await vi.advanceTimersByTimeAsync(ms)
  await flushPromises()
}

async function open(start: Record<string, number> = GOOD) {
  values = { ...start }
  const wrapper = mountWithApp(MotorsPage, { attachTo: document.body })
  mounted.push(wrapper)
  setVehicle()
  await flushPromises()
  await wrapper.get('[data-testid="motor-test-enable"]').setValue(true)
  await wrapper.get('[data-testid="motor-test-props"]').setValue(true)
  await get(wrapper, 'start').trigger('click')
  await flushPromises()
  return wrapper
}

interface Frame {
  /** The place (motor number) output i + 1 is wired to. */
  wired: number[]
  /** Outputs whose motor turns the wrong way. */
  wrongWay?: number[]
  silent?: number[]
}
/** Spins the next motor and answers as the frame shows it. */
async function answerNext(w: VueWrapper, frame: Frame) {
  await get(w, 'spin').trigger('click')
  await flushPromises()
  const hold = sent().at(-1)!
  if (hold.kind !== 'motor_test_hold') throw new Error(`unexpected ${hold.kind}`)
  const motor = QUAD_X.find((m) => m.testOrder === hold.motor)!.motor
  const output = [1, 2, 3, 4].find((n) => motorOfFunction(values[`SERVO${n}_FUNCTION`]!) === motor)!
  await advance(2000)
  if (frame.silent?.includes(output)) {
    await get(w, 'nothing').trigger('click')
  } else {
    const place = frame.wired[output - 1]!
    await w.get(`[data-motor="${place}"]`).trigger('click')
    const right = QUAD_X.find((m) => m.motor === place)!.spin
    const wrong = right === 'cw' ? 'ccw' : 'cw'
    await get(w, frame.wrongWay?.includes(output) ? wrong : right).trigger('click')
  }
  // The vehicle's next heartbeat no longer shows the test's arm.
  await advance(1700)
}
async function answerAll(w: VueWrapper, frame: Frame) {
  for (let i = 0; i < 4; i += 1) await answerNext(w, frame)
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval', 'setTimeout', 'clearTimeout'] })
  vehicleAction.mockReset()
  vehicleAction.mockResolvedValue({ outcome: 'accepted' })
  paramsSet.mockReset()
  paramsSet.mockImplementation((_id, name, value) => {
    values[name] = value
    return Promise.resolve({ outcome: 'done', param: paramOf(name, value) })
  })
  download.mockImplementation(() =>
    Promise.resolve({
      outcome: 'done',
      list: {
        system_id: 1,
        params: Object.entries(values).map(([name, value]) => paramOf(name, value)),
        source: 'ftp',
        has_defaults: false,
        revision: 0,
        duration_ms: 1,
      },
    }),
  )
})
afterEach(() => {
  while (mounted.length) mounted.pop()?.unmount()
  vi.useRealTimers()
})

describe('MotorMappingCard', () => {
  it('finds two swapped motors, writes the exchange and finds nothing on the second pass', async () => {
    const w = await open()
    const frame = { wired: [3, 2, 1, 4] }
    await answerAll(w, frame)
    expect(get(w, 'row-1').text()).toContain('Motor 1')
    expect(get(w, 'row-1').text()).toContain('Motor 3')
    expect(paramsSet).not.toHaveBeenCalled()

    await get(w, 'write').trigger('click')
    await flushPromises()
    expect(paramsSet.mock.calls.map((c) => c.slice(1))).toEqual([
      ['SERVO1_FUNCTION', 35],
      ['SERVO3_FUNCTION', 33],
    ])
    // No motor may spin before the vehicle uses the new functions.
    expect(has(w, 'written')).toBe(false)
    await advance(1500)
    await get(w, 'check').trigger('click')
    await answerAll(w, frame)
    expect(get(w, 'verdict').text()).toContain('Every motor is on the right output')
    expect(has(w, 'write')).toBe(false)
    await get(w, 'close').trigger('click')
    expect(w.find('[data-testid="motor-sliders"]').exists()).toBe(true)
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('spins one motor per press, for 2 s, and never the next one by itself', async () => {
    const w = await open()
    expect(vehicleAction).not.toHaveBeenCalled()
    await get(w, 'spin').trigger('click')
    expect(sent()).toEqual([{ kind: 'motor_test_hold', motor: 1, count: 1, throttle_pct: 8 }])
    await advance(1900)
    expect(sent().some((a) => a.kind === 'motor_test_stop')).toBe(false)
    await advance(200)
    expect(sent().at(-1)).toEqual({ kind: 'motor_test_stop' })
    await advance(1700)
    await w.get('[data-motor="1"]').trigger('click')
    await get(w, 'ccw').trigger('click')
    const count = vehicleAction.mock.calls.length
    await advance(10_000)
    expect(vehicleAction.mock.calls.length).toBe(count)
    expect(get(w, 'count').text()).toContain('Motor 2 of 4')
  })

  it('takes no answer before a spin, a place only once, and Back undoes', async () => {
    const w = await open()
    await w.get('[data-motor="1"]').trigger('click')
    expect(get(w, 'cw').element.disabled).toBe(true)
    expect(get(w, 'nothing').element.disabled).toBe(true)
    // The picture does not give the expected order or direction away.
    expect(w.findAll('[data-motor] text').map((e) => e.text())).toEqual(
      ['M1', 'M2', 'M3', 'M4'].flatMap((m) => ['?', m]),
    )
    await answerNext(w, { wired: [2, 1, 3, 4] })
    expect(w.get('[data-motor="2"]').attributes('aria-disabled')).toBe('true')
    expect(w.get('[data-motor="2"] text').text()).toBe(testLetter(1))
    await get(w, 'spin').trigger('click')
    await w.get('[data-motor="2"]').trigger('click')
    expect(get(w, 'cw').element.disabled).toBe(true)
    await get(w, 'back').trigger('click')
    expect(sent().at(-1)).toEqual({ kind: 'motor_test_stop' })
    expect(get(w, 'count').text()).toContain('Motor 1 of 4')
    expect(w.get('[data-motor="2"]').attributes('aria-disabled')).toBe('true')
  })

  it('offers the reversal with DShot, once, and asks for a reboot', async () => {
    const w = await open({ ...GOOD, MOT_PWM_TYPE: 6, SERVO_DSHOT_ESC: 1, SERVO_BLH_RVMASK: 0 })
    await answerAll(w, { wired: [1, 2, 3, 4], wrongWay: [2, 4] })
    expect(get(w, 'row-2').text()).toContain('Wrong way')
    expect(has(w, 'wires')).toBe(false)
    await get(w, 'reverse').setValue(false)
    expect(has(w, 'write')).toBe(false)
    expect(get(w, 'wires').text()).toContain('2, 4')
    await get(w, 'reverse').setValue(true)
    await get(w, 'write').trigger('click')
    await advance(1500)
    expect(paramsSet.mock.calls.map((c) => c.slice(1))).toEqual([['SERVO_BLH_RVMASK', 0b1010]])
    expect(get(w, 'written').text()).toContain('Reboot the vehicle')
    expect(has(w, 'check')).toBe(false)
  })

  it('asks to swap wires without DShot, and writes nothing', async () => {
    const w = await open()
    await answerAll(w, { wired: [1, 2, 3, 4], wrongWay: [3] })
    expect(get(w, 'wires').text()).toContain('output 3')
    expect(has(w, 'reverse')).toBe(false)
    expect(has(w, 'write')).toBe(false)
  })

  it('does not write while a silent motor sits where another one belongs', async () => {
    const w = await open()
    await answerAll(w, { wired: [4, 2, 3, 1], silent: [4] })
    expect(get(w, 'stuck').text()).toContain('Motor 4')
    expect(has(w, 'write')).toBe(false)
  })

  it('keeps what is left when a write fails, says not to fly, and sends the rest', async () => {
    const w = await open()
    await answerAll(w, { wired: [2, 1, 3, 4] })
    const good = paramsSet.getMockImplementation()!
    paramsSet.mockImplementationOnce(good)
    paramsSet.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'no_vehicle' } })
    await get(w, 'write').trigger('click')
    await flushPromises()
    expect(get(w, 'failed').text()).toContain("Don't fly")
    expect(get(w, 'write').text()).toContain('Write 1')
    await get(w, 'write').trigger('click')
    await advance(1500)
    expect(has(w, 'written')).toBe(true)
    expect([values.SERVO1_FUNCTION, values.SERVO2_FUNCTION]).toEqual([34, 33])
  })

  /** Another GCS writes to the vehicle, and the list is read again. */
  async function changeElsewhere(patch: Record<string, number>) {
    Object.assign(values, patch)
    await useParamsStore().download()
    await flushPromises()
  }

  it('closes, in every phase, when the motor settings change from elsewhere', async () => {
    for (const answered of [1, 4]) {
      const w = await open()
      for (let i = 0; i < answered; i += 1) await answerNext(w, { wired: [2, 1, 3, 4] })
      await changeElsewhere({ SERVO3_FUNCTION: 36, SERVO4_FUNCTION: 35 })
      expect(w.find('[data-testid="motor-mapping"]').exists()).toBe(false)
      expect(paramsSet).not.toHaveBeenCalled()
      w.unmount()
      mounted.pop()
    }
  })

  it('waits for the reboot before it judges or turns back a reversal', async () => {
    const w = await open({ ...GOOD, MOT_PWM_TYPE: 6, SERVO_DSHOT_ESC: 1, SERVO_BLH_RVMASK: 0 })
    await answerAll(w, { wired: [1, 2, 3, 4], wrongWay: [2] })
    await get(w, 'write').trigger('click')
    await advance(1500)
    await get(w, 'close').trigger('click')
    expect(get(w, 'start').element.disabled).toBe(true)
    expect(get(w, 'hint').text()).toContain('SERVO_BLH_RVMASK')
  })

  it('never writes the mapping of one vehicle to another', async () => {
    const w = await open()
    await answerAll(w, { wired: [2, 1, 3, 4] })
    let finish: () => void = () => {}
    paramsSet.mockImplementationOnce(
      (_id, name, value) =>
        new Promise((resolve) => {
          finish = () => resolve({ outcome: 'done', param: paramOf(name, value) })
        }),
    )
    await get(w, 'write').trigger('click')
    setVehicle({ system_id: 2 })
    await flushPromises()
    finish()
    await advance(2000)
    expect(paramsSet.mock.calls.map((c) => c[0])).toEqual([1])
    expect(w.find('[data-testid="motor-mapping"]').exists()).toBe(false)
  })

  it('goes on when a write that seemed lost had reached the vehicle', async () => {
    const w = await open()
    await answerAll(w, { wired: [2, 1, 3, 4] })
    const good = paramsSet.getMockImplementation()!
    paramsSet.mockImplementationOnce(good)
    paramsSet.mockImplementationOnce(async (id, name, value) => {
      await good(id, name, value)
      return { outcome: 'failed', error: { kind: 'no_vehicle' } }
    })
    await get(w, 'write').trigger('click')
    await flushPromises()
    expect(has(w, 'failed')).toBe(true)
    await changeElsewhere({})
    await advance(1500)
    expect(has(w, 'written')).toBe(true)
  })

  it('keeps the fields locked until a write that outlives the page has ended', async () => {
    const w = await open()
    await answerAll(w, { wired: [2, 1, 3, 4] })
    let finish: () => void = () => {}
    paramsSet.mockImplementationOnce(
      (_id, name, value) =>
        new Promise((resolve) => {
          finish = () => resolve({ outcome: 'done', param: paramOf(name, value) })
        }),
    )
    await get(w, 'write').trigger('click')
    w.unmount()
    mounted.pop()
    expect(useParamsStore().writeLock).toBe(true)
    finish()
    await advance(2000)
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('closes with nothing written when the vehicle arms or the link drops', async () => {
    for (const patch of [{ armed: true }, { stale: true }]) {
      const w = await open()
      await answerAll(w, { wired: [2, 1, 3, 4] })
      setVehicle(patch)
      await flushPromises()
      expect(w.find('[data-testid="motor-mapping"]').exists()).toBe(false)
      expect(useParamsStore().writeLock).toBe(false)
      expect(paramsSet).not.toHaveBeenCalled()
      w.unmount()
      mounted.pop()
    }
  })

  it('stops the motor when it closes or the page is left', async () => {
    const w = await open()
    await get(w, 'spin').trigger('click')
    await get(w, 'close').trigger('click')
    expect(sent().at(-1)).toEqual({ kind: 'motor_test_stop' })
  })

  it('is not offered while a motor is on no output or on two', async () => {
    const w = await open({ ...GOOD, SERVO3_FUNCTION: 0 })
    expect(has(w, 'spin')).toBe(false)
    expect(get(w, 'start').element.disabled).toBe(true)
    expect(get(w, 'hint').text()).toContain('Motor 3 is on no output')
    w.unmount()
    mounted.pop()
    const w2 = await open({ ...GOOD, SERVO5_FUNCTION: 34 })
    expect(get(w2, 'hint').text()).toContain('Motor 2 is on outputs 2, 5')
  })
})
