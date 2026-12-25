import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamMetaResult, ParamResult, ParamSetResult } from '@/services/paramsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import { NumberField, SelectField } from '@/ui'
import PidTuningPage from './PidTuningPage.vue'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number, held: boolean) => Promise<ParamSetResult>>()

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

/** An untuned 4.7 multicopter. */
const VALUES: Record<string, number> = {
  ATC_RAT_RLL_P: 0.135,
  ATC_RAT_PIT_P: 0.135,
  ATC_RAT_RLL_FF: 0,
  ATC_RAT_PIT_FF: 0,
  ATC_RAT_YAW_P: 0.18,
  MOT_THST_EXPO: 0.65,
  INS_GYRO_FILTER: 20,
  BATT_LOW_VOLT: 10.5,
  PSC_D_ACC_P: 0.05,
}

/** `param_revision` 0: its list is read, so a changed state does not read it again. */
function setVehicle(patch: Partial<VehicleInfo> = {}) {
  useGcsStore().snapshot = {
    ...emptySnapshot(),
    links: [link()],
    vehicles: [vehicle({ param_revision: 0, ...patch })],
  }
}
const ok = (name: string, value: number): ParamSetResult => ({
  outcome: 'done',
  param: { name, value, param_type: 'float', index: 0, default_value: null },
})
const sent = () => paramsSet.mock.calls.map(([, name, value]) => [name, value])

const mounted: VueWrapper[] = []
async function mountPage(values: Record<string, number> = VALUES, patch: Partial<VehicleInfo> = {}) {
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
  const wrapper = mountWithApp(PidTuningPage, { attachTo: document.body })
  mounted.push(wrapper)
  setVehicle({ param_revision: null, ...patch })
  await flushPromises()
  setVehicle(patch)
  await flushPromises()
  return wrapper
}
const id = (name: string) => `[data-testid="${name}"]`
const press = async (wrapper: VueWrapper, name: string) => {
  await wrapper.get(id(name)).trigger('click')
  await flushPromises()
}
async function review(wrapper: VueWrapper, prop = 10) {
  const [propField, cellsField] = wrapper.findAllComponents(NumberField)
  propField!.vm.$emit('update:modelValue', prop)
  cellsField!.vm.$emit('update:modelValue', 4)
  wrapper.findComponent(SelectField).vm.$emit('update:modelValue', 'lipo')
  await flushPromises()
  await wrapper.get(id('initial-tune-input')).trigger('submit')
  await flushPromises()
}
async function edit(wrapper: VueWrapper, name: string, text: string) {
  const field = wrapper.get<HTMLInputElement>(`${id(`param-field-${name}`)} ${id('param-value')}`)
  field.element.focus()
  await field.setValue(text)
  await field.trigger('keydown', { key: 'Enter' })
  await flushPromises()
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
  download.mockReset()
  paramsSet.mockReset()
  paramsSet.mockImplementation((_id, name, value) => Promise.resolve(ok(name, value)))
})
afterEach(() => {
  mounted.splice(0).forEach((w) => w.unmount())
  vi.useRealTimers()
  document.body.innerHTML = ''
})

describe('Starting values', () => {
  it('writes nothing until Write, and then only the ticked values', async () => {
    const wrapper = await mountPage()
    expect(wrapper.get(id('initial-tune-calculate')).attributes('disabled')).toBeDefined()
    await review(wrapper)
    expect(wrapper.get(id('initial-tune-row-INS_GYRO_FILTER')).text()).toMatch(/20.*42/)
    expect(useParamsStore().writeLock).toBe(true)
    expect(paramsSet).not.toHaveBeenCalled()

    await press(wrapper, 'initial-tune-write')
    // The battery failsafe voltage was shown but not ticked.
    expect(sent()).toEqual([
      ['MOT_THST_EXPO', 0.6],
      ['INS_GYRO_FILTER', 42],
    ])
    expect(wrapper.get(id('initial-tune-hover')).text()).toContain('PSC_D_ACC_P to 0.1')
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('writes a battery voltage once it is ticked, and not what is unticked', async () => {
    const wrapper = await mountPage()
    await review(wrapper)
    const box = (name: string) => wrapper.get<HTMLInputElement>(`${id(`initial-tune-row-${name}`)} input`)
    expect(box('BATT_LOW_VOLT').element.checked).toBe(false)
    await box('BATT_LOW_VOLT').setValue(true)
    await box('MOT_THST_EXPO').setValue(false)
    await press(wrapper, 'initial-tune-write')
    expect(sent()).toEqual([
      ['INS_GYRO_FILTER', 42],
      ['BATT_LOW_VOLT', 14.4],
    ])
  })

  it('warns about a tuned drone and about sizes outside the published range', async () => {
    const fresh = await mountPage()
    await review(fresh)
    expect(fresh.find(id('initial-tune-tuned')).exists()).toBe(false)
    expect(fresh.find(id('initial-tune-estimate')).exists()).toBe(false)
    mounted.splice(0).forEach((w) => w.unmount())

    const tuned = await mountPage({ ...VALUES, ATC_RAT_RLL_P: 0.09 })
    await review(tuned, 3)
    expect(tuned.get(id('initial-tune-tuned')).text()).toContain('ATC_RAT_RLL_P')
    expect(tuned.find(id('initial-tune-estimate')).exists()).toBe(true)
    expect(tuned.get(id('initial-tune-write')).attributes('disabled')).toBeUndefined()
  })

  it('is off while armed, and arming closes a review unwritten', async () => {
    const wrapper = await mountPage(VALUES, { armed: true })
    expect(wrapper.get(id('initial-tune-blocked')).text()).toContain('Disarm')
    await review(wrapper)
    expect(wrapper.find(id('initial-tune-review')).exists()).toBe(false)

    setVehicle({ armed: false })
    await flushPromises()
    await review(wrapper)
    expect(wrapper.find(id('initial-tune-review')).exists()).toBe(true)
    setVehicle({ armed: true })
    await flushPromises()
    expect(wrapper.find(id('initial-tune-review')).exists()).toBe(false)
    expect(useParamsStore().writeLock).toBe(false)
    expect(paramsSet).not.toHaveBeenCalled()
  })

  it('stops between two writes when the vehicle is armed', async () => {
    const wrapper = await mountPage()
    await review(wrapper)
    paramsSet.mockImplementation((_id, name, value) => {
      setVehicle({ armed: true })
      return Promise.resolve(ok(name, value))
    })
    await press(wrapper, 'initial-tune-write')
    expect(paramsSet).toHaveBeenCalledTimes(1)
    expect(wrapper.find(id('initial-tune-input')).exists()).toBe(true)
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('keeps the review open with what is left when a write fails', async () => {
    const wrapper = await mountPage()
    await review(wrapper)
    paramsSet.mockImplementation((_id, name, value) =>
      Promise.resolve(
        name === 'INS_GYRO_FILTER' ? { outcome: 'failed', error: { kind: 'no_reply' } } : ok(name, value),
      ),
    )
    await press(wrapper, 'initial-tune-write')
    expect(wrapper.find(id('initial-tune-failed')).exists()).toBe(true)
    expect(wrapper.find(id('initial-tune-row-MOT_THST_EXPO')).exists()).toBe(false)
    expect(wrapper.find(id('initial-tune-row-INS_GYRO_FILTER')).exists()).toBe(true)
  })

  it('closes the review when someone else changes a value in it', async () => {
    const wrapper = await mountPage()
    await review(wrapper)
    const params = useParamsStore()
    params.list = {
      ...params.list!,
      params: params.list!.params.map((p) => (p.name === 'MOT_THST_EXPO' ? { ...p, value: 0.5 } : p)),
    }
    await flushPromises()
    expect(wrapper.find(id('initial-tune-review')).exists()).toBe(false)
    expect(params.writeLock).toBe(false)
    expect(paramsSet).not.toHaveBeenCalled()
  })

  it('never writes to another vehicle', async () => {
    const wrapper = await mountPage()
    await review(wrapper)
    setVehicle({ system_id: 2 })
    await flushPromises()
    expect(wrapper.find(id('initial-tune-review')).exists()).toBe(false)
    expect(paramsSet).not.toHaveBeenCalled()
  })
})

describe('Lock roll and pitch', () => {
  it('writes both axes for one edit, from either side', async () => {
    const wrapper = await mountPage()
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(sent()).toEqual([
      ['ATC_RAT_RLL_P', 0.1],
      ['ATC_RAT_PIT_P', 0.1],
    ])
    paramsSet.mockClear()
    await edit(wrapper, 'ATC_RAT_PIT_P', '0.12')
    expect(sent()).toEqual([
      ['ATC_RAT_PIT_P', 0.12],
      ['ATC_RAT_RLL_P', 0.12],
    ])
    paramsSet.mockClear()
    await edit(wrapper, 'ATC_RAT_YAW_P', '0.2')
    expect(sent()).toEqual([['ATC_RAT_YAW_P', 0.2]])
  })

  it('starts off when roll and pitch differ, and then writes one axis only', async () => {
    const wrapper = await mountPage({ ...VALUES, ATC_RAT_PIT_P: 0.15 })
    expect(wrapper.get('[role="switch"]').attributes('aria-checked')).toBe('false')
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(sent()).toEqual([['ATC_RAT_RLL_P', 0.1]])
    await wrapper.get('[role="switch"]').trigger('click')
    expect(wrapper.get(id('tuning-differ')).text()).toContain('ATC_RAT_RLL_P')
  })

  it('leaves pitch alone when roll was refused', async () => {
    const wrapper = await mountPage()
    paramsSet.mockResolvedValue({ outcome: 'failed', error: { kind: 'no_reply' } })
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(paramsSet).toHaveBeenCalledTimes(1)
  })

  it('does not write pitch to a vehicle armed in between, and says that they differ', async () => {
    const wrapper = await mountPage()
    paramsSet.mockImplementation((_id, name, value) => {
      setVehicle({ armed: true })
      return Promise.resolve(ok(name, value))
    })
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(sent()).toEqual([['ATC_RAT_RLL_P', 0.1]])
    expect(wrapper.get(id('tuning-differ')).text()).toContain('ATC_RAT_RLL_P')
  })

  it('names both axes while armed, and one hold writes both', async () => {
    const wrapper = await mountPage(VALUES, { armed: true })
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(paramsSet).not.toHaveBeenCalled()
    const row = wrapper.get(id('param-field-ATC_RAT_RLL_P'))
    expect(row.get(id('param-field-also')).text()).toBe('also pitch')
    await row.get(id('param-write-hold')).trigger('pointerdown')
    vi.advanceTimersByTime(1600)
    await flushPromises()
    expect(sent()).toEqual([
      ['ATC_RAT_RLL_P', 0.1],
      ['ATC_RAT_PIT_P', 0.1],
    ])
    expect(paramsSet.mock.calls.map((call) => call[3])).toEqual([true, true])
  })

  it('does not write pitch to another vehicle', async () => {
    const wrapper = await mountPage()
    paramsSet.mockImplementation((_id, name, value) => {
      setVehicle({ system_id: 2 })
      return Promise.resolve(ok(name, value))
    })
    await edit(wrapper, 'ATC_RAT_RLL_P', '0.1')
    expect(paramsSet).toHaveBeenCalledTimes(1)
  })
})

describe('Controllers', () => {
  it('shows advanced rows only when asked', async () => {
    const wrapper = await mountPage()
    expect(wrapper.find(id('param-field-ATC_RAT_RLL_FF')).exists()).toBe(false)
    await wrapper.findAll('[role="switch"]')[1]!.trigger('click')
    expect(wrapper.find(id('param-field-ATC_RAT_RLL_FF')).exists()).toBe(true)
  })

  it('has no calculator for a helicopter and says so for other vehicles', async () => {
    const heli = await mountPage({ ATC_RAT_RLL_P: 0.1, ATC_RAT_PIT_P: 0.1 })
    expect(heli.find(id('initial-tune')).exists()).toBe(false)
    expect(heli.find(id('param-field-ATC_RAT_RLL_P')).exists()).toBe(true)
    mounted.splice(0).forEach((w) => w.unmount())
    const rover = await mountPage({ ATC_STR_RAT_P: 0.2 }, { class: 'rover' })
    expect(rover.find(id('tuning-none')).exists()).toBe(true)
  })
})
