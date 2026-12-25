import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { emptySnapshot } from '@/services/gcsApi'
import type { ParamResult, ParamSetResult } from '@/services/paramsApi'
import { link, telemetry, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useArmingReportStore } from '@/stores/armingReport'
import { useMessagesStore } from '@/stores/messages'
import ArmingChecksCard from './ArmingChecksCard.vue'
import { ARMING_CHECKS, allChecks, skippedChecks, valueSkipping, type ArmingParam } from './armingChecks'
import { checkOf, checkResults, type ArmingFacts } from './armingResults'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const paramsSet = vi.fn<(id: number, name: string, value: number) => Promise<ParamSetResult>>()
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsSet: (id: number, name: string, value: number) => paramsSet(id, name, value),
  paramsGet: vi.fn(),
  paramsExport: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

const COMPASS = 2
const GPS = 3

describe('the value of the arming checks', () => {
  it('means the opposite in the two parameters', () => {
    expect(valueSkipping('ARMING_SKIPCHK', new Set([COMPASS, GPS]))).toBe(12)
    // Every known check (bits 1 to 20) but the compass and the GPS.
    expect(valueSkipping('ARMING_CHECK', new Set([COMPASS, GPS]))).toBe(2 ** 21 - 2 - 12)
  })

  it('has its own values for all on and all off', () => {
    expect(valueSkipping('ARMING_SKIPCHK', new Set())).toBe(0)
    expect(valueSkipping('ARMING_SKIPCHK', allChecks())).toBe(-1)
    expect(valueSkipping('ARMING_CHECK', new Set())).toBe(1)
    expect(valueSkipping('ARMING_CHECK', allChecks())).toBe(0)
  })

  it.each<ArmingParam>(['ARMING_SKIPCHK', 'ARMING_CHECK'])('reads back what it wrote in %s', (param) => {
    for (const off of [new Set<number>(), new Set([COMPASS]), new Set([1, 9, 20]), allChecks()])
      expect(skippedChecks(param, valueSkipping(param, off))).toEqual(off)
  })

  it('reads "all" of the old parameter whatever its other bits say', () => {
    expect(skippedChecks('ARMING_CHECK', 1 + 4).size).toBe(0)
  })
})

describe('how each check went', () => {
  const NOW = 1_000_000
  const results = (reasons: string[], facts: Partial<ArmingFacts> = {}) => {
    const map = checkResults({
      prearm: 'failing',
      prearmAtUnixMs: NOW,
      report: { atUnixMs: NOW - 5000, reasons },
      off: new Set(),
      notBeforeUnixMs: 0,
      nowUnixMs: NOW,
      ...facts,
    })
    return (key: Parameters<typeof map.get>[0]) => map.get(key)?.state
  }

  it.each([
    ['Compass not calibrated', 'compass'],
    ['Check mag field: 1200, max 875, min 185', 'compass'],
    ['GPS 1: Bad fix', 'gps'],
    ['GPS 1 still configuring this GPS', 'gpsConfig'],
    ['AHRS: waiting for home', 'gps'],
    ['AHRS: EKF3 not started', 'basic'],
    ['3D Accel calibration needed', 'ins'],
    ['Battery 1 below minimum arming voltage', 'battery'],
    ['Battery failsafe', 'voltage'],
    ['Radio failsafe on', 'rc'],
    ['RC not found', 'rc'],
    ['Throttle below failsafe', 'rc'],
    ['Mode channel and RC6_OPTION conflict', 'parameters'],
    ['Polygon fence(s) invalid', 'basic'],
    ['Motors: Check frame class and type', null],
  ])('knows the check behind "%s"', (reason, check) => {
    expect(checkOf(reason)).toBe(check)
  })

  it('fails the check that is named and passes the others', () => {
    const state = results(['GPS 1: Bad fix'])
    expect([state('gps'), state('compass')]).toEqual(['fail', 'pass'])
  })

  it('passes nothing when the vehicle may have stopped early', () => {
    const state = results(['Motors: Check frame class and type', 'GPS 1: Bad fix'])
    expect([state('gps'), state('compass')]).toEqual(['fail', 'unknown'])
  })

  it('does not pass a check that a failing one hides', () => {
    expect(results(['Gyros not healthy'])('fft')).toBe('unknown')
  })

  it('passes all when the vehicle is ready, but never a check that is off', () => {
    const state = results([], { prearm: 'passing', report: null, off: new Set([COMPASS]) })
    expect([state('gps'), state('compass')]).toEqual(['pass', 'off'])
  })

  it('ignores what was said before the setting changed, and old reasons', () => {
    expect(results(['GPS 1: Bad fix'], { notBeforeUnixMs: NOW - 1000 })('compass')).toBe('unknown')
    expect(results(['GPS 1: Bad fix'], { nowUnixMs: NOW + 60_000 })('gps')).toBe('unknown')
    expect(results([], { prearm: 'passing', notBeforeUnixMs: NOW + 1 })('gps')).toBe('unknown')
  })

  it('knows nothing without a result', () => {
    expect(results(['GPS 1: Bad fix'], { prearm: null })('gps')).toBe('unknown')
    expect(results([], { report: null })('compass')).toBe('unknown')
  })
})

async function open(values: Record<string, number>, armed = false) {
  download.mockResolvedValue({
    outcome: 'done',
    list: {
      system_id: 1,
      params: Object.entries(values).map(([name, value], index) => ({
        name,
        value,
        param_type: 'int32',
        index,
        default_value: null,
      })),
    },
  } as unknown as ParamResult)
  const wrapper = mountWithApp(ArmingChecksCard)
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ armed })] }
  await flushPromises()
  const box = (key: string) => wrapper.get<HTMLInputElement>(`[data-testid="arming-check-${key}"] input`)
  return { wrapper, box }
}

describe('ArmingChecksCard', () => {
  beforeEach(() => {
    paramsSet.mockReset()
    paramsSet.mockImplementation((_id, name, value) =>
      Promise.resolve({
        outcome: 'done',
        param: { name, value, param_type: 'int32' },
      } as unknown as ParamSetResult),
    )
  })

  it('shows which checks run', async () => {
    const { wrapper, box } = await open({ ARMING_SKIPCHK: 4 })
    expect(wrapper.findAll('input[type="checkbox"]')).toHaveLength(ARMING_CHECKS.length)
    expect(box('compass').element.checked).toBe(false)
    expect(box('gps').element.checked).toBe(true)
    expect(wrapper.get('[data-testid="param-field-effect"]').text()).toBe(
      'Not checked before arming: Compass.',
    )
  })

  it('writes a changed tick only on Write', async () => {
    const { wrapper, box } = await open({ ARMING_SKIPCHK: 0 })
    await box('compass').setValue(false)
    await flushPromises()
    expect(paramsSet).not.toHaveBeenCalled()
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    await flushPromises()
    expect(paramsSet.mock.calls[0]?.slice(0, 3)).toEqual([1, 'ARMING_SKIPCHK', 4])
  })

  it('turns every check back on', async () => {
    const { wrapper } = await open({ ARMING_SKIPCHK: -1 })
    expect(wrapper.text()).toContain('arms even when something is wrong')
    await wrapper.get('[data-testid="arming-all-on"]').trigger('click')
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    await flushPromises()
    expect(paramsSet.mock.calls[0]?.slice(0, 3)).toEqual([1, 'ARMING_SKIPCHK', 0])
  })

  it('writes the old parameter the other way round', async () => {
    const { wrapper } = await open({ ARMING_CHECK: 0 })
    await wrapper.get('[data-testid="arming-all-on"]').trigger('click')
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    await flushPromises()
    expect(paramsSet.mock.calls[0]?.slice(0, 3)).toEqual([1, 'ARMING_CHECK', 1])
  })

  it('needs a hold while armed', async () => {
    const { wrapper, box } = await open({ ARMING_SKIPCHK: 0 }, true)
    await box('gps').setValue(false)
    await flushPromises()
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="param-write-hold"]').exists()).toBe(true)
  })

  it('shows a dot per check, with the reason of a failure', async () => {
    const { wrapper } = await open({ ARMING_SKIPCHK: 2 })
    const health = { load_pct: 1, unhealthy: [], sensors: [], prearm: 'failing' as const, age_ms: 100 }
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ telemetry: telemetry({ health }) })],
    }
    const said = (seq: number, text: string, severity: 'critical' | 'debug') => ({
      seq,
      system_id: 1,
      component_id: 1,
      severity,
      text,
      count: 1,
      first_unix_ms: Date.now(),
      last_unix_ms: Date.now(),
      vehicle_boot_ms: null,
    })
    useMessagesStore().ingest([
      said(1, 'PreArm: Compass not calibrated', 'critical'),
      // The barometer check is off: its text is only a note.
      said(2, 'PreArm: Baro: not healthy', 'debug'),
    ])
    await flushPromises()
    const dot = (key: string) => wrapper.get(`[data-testid="arming-result-${key}"]`)
    expect(dot('compass').attributes()).toMatchObject({ 'data-state': 'fail', 'aria-label': 'Fails' })
    expect(wrapper.get('[data-testid="arming-check-compass"]').text()).toContain('Compass not calibrated')
    expect(dot('gps').attributes('data-state')).toBe('pass')
    expect(dot('baro').attributes('data-state')).toBe('off')
  })

  it('does not take "ready" from before the checks changed', async () => {
    const { wrapper } = await open({ ARMING_SKIPCHK: -1 })
    const report = useArmingReportStore()
    const passing = (age_ms: number) => {
      const health = { load_pct: 1, unhealthy: [], sensors: [], prearm: 'passing' as const, age_ms }
      useGcsStore().snapshot = {
        ...emptySnapshot(),
        links: [link()],
        vehicles: [vehicle({ telemetry: telemetry({ health }) })],
      }
    }
    passing(100)
    await flushPromises()
    expect(report.passIsOld).toBe(false)
    await wrapper.get('[data-testid="arming-all-on"]').trigger('click')
    await flushPromises()
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    await flushPromises()
    expect(report.passIsOld).toBe(true)

    const now = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 5000)
    passing(100)
    await flushPromises()
    expect(report.passIsOld).toBe(false)
    now.mockRestore()
  })

  it('says so when the vehicle has neither parameter', async () => {
    const { wrapper } = await open({ FRAME_CLASS: 1 })
    expect(wrapper.find('[data-testid="arming-unknown"]').exists()).toBe(true)
    expect(wrapper.find('input').exists()).toBe(false)
  })
})
