import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamResult, ParamSetResult } from '@/services/paramsApi'
import type { QuickTuneOffer, QuickTuneResult } from '@/services/quicktuneApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { useGcsStore } from './gcs'
import { useMessagesStore } from './messages'
import { useParamsStore } from './params'
import { useQuickTuneStore } from './quicktune'

const install = vi.fn<(id: number, replace: boolean) => Promise<QuickTuneResult>>()
const action = vi.fn<(kind: string) => void>()
/** What the made-up drone has. */
let values: Record<string, number>
/** What happens when its scripts restart. */
let onScripts: () => void

vi.mock('@/services/quicktuneApi', () => ({
  quicktuneInstall: (id: number, replace: boolean) => install(id, replace),
  quicktuneOffer: (): Promise<QuickTuneOffer> =>
    Promise.resolve({
      kind: 'script',
      script: { release: 'Copter-4.7.3', url: 'https://example', known: true, for_development: false },
    }),
}))
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: ({ action: { kind } }: { action: { kind: string } }) => {
    action(kind)
    if (kind === 'reboot')
      setTimeout(() => setVehicle({ reboots: useGcsStore().snapshot.vehicles[0]!.reboots + 1 }), 1000)
    if (kind === 'restart_scripts') setTimeout(() => onScripts(), 1000)
    return Promise.resolve({ outcome: 'accepted' })
  },
}))
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number): Promise<ParamResult> =>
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
  paramsSet: (_: number, name: string, value: number): Promise<ParamSetResult> => {
    values[name] = value
    return Promise.resolve({
      outcome: 'done',
      param: { name, value, param_type: 'float', index: 0, default_value: null },
    })
  },
  paramsGet: vi.fn(),
}))

function setVehicle(patch: Partial<VehicleInfo> = {}) {
  const gcs = useGcsStore()
  const now = gcs.snapshot.vehicles[0] ?? vehicle({ param_revision: 0, reboots: 0 })
  gcs.snapshot = { ...emptySnapshot(), links: [link()], vehicles: [{ ...now, ...patch }] }
}
let seq = 0
const say = (text: string, severity: 'critical' | 'info' = 'critical') =>
  useMessagesStore().ingest([
    {
      seq: (seq += 1),
      system_id: 1,
      component_id: 1,
      severity,
      text,
      count: 1,
      first_unix_ms: Date.now(),
      last_unix_ms: Date.now(),
    } as never,
  ])
const loaded = () => {
  values.QUIK_ENABLE ??= 0
  say('Quicktune for multicopter loaded', 'info')
}
const actions = () => action.mock.calls.map(([kind]) => kind)

async function setUp(first: Record<string, number>) {
  values = first
  setVehicle()
  const store = useQuickTuneStore()
  await useParamsStore().download()
  await flushPromises()
  return store
}
/** Runs the clock until the installation ended or needs the pilot. */
const settle = () => vi.advanceTimersByTimeAsync(120_000)

beforeEach(() => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  install.mockReset().mockResolvedValue({ outcome: 'done' })
  action.mockReset()
  onScripts = loaded
})
afterEach(() => {
  vi.useRealTimers()
})

describe('QuickTune installation', () => {
  it('turns scripting on, reboots, stores the script, restarts scripts and turns it on', async () => {
    const store = await setUp({ SCR_ENABLE: 0 })
    void store.start()
    await flushPromises()
    expect(useParamsStore().writeLock).toBe(true)
    await settle()
    expect(store.job).toBeNull()
    expect(actions()).toEqual(['reboot', 'restart_scripts'])
    expect(install.mock.calls).toEqual([[1, false]])
    expect(values).toMatchObject({ SCR_ENABLE: 1, QUIK_ENABLE: 1 })
    expect(useParamsStore().writeLock).toBe(false)
  })

  it('does not reboot when scripting is on, nor download when the script runs', async () => {
    const store = await setUp({ SCR_ENABLE: 1, QUIK_ENABLE: 0 })
    void store.start()
    await settle()
    expect(actions()).toEqual([])
    expect(install).not.toHaveBeenCalled()
    expect(values.QUIK_ENABLE).toBe(1)
  })

  it('stops at a failed download and goes on from there', async () => {
    const store = await setUp({ SCR_ENABLE: 0 })
    install.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'network', message: 'no route' } })
    void store.start()
    await settle()
    expect(store.job).toMatchObject({ stage: 'store', running: false, asks: false })
    expect(store.job?.failure).toContain('no route')
    void store.start()
    await settle()
    expect(store.job).toBeNull()
    expect(actions()).toEqual(['reboot', 'restart_scripts'])
  })

  it.each([
    [
      'replace',
      [
        [1, false],
        [1, true],
      ],
    ],
    ['keep', [[1, false]]],
  ] as const)('asks before it touches a script on the card: %s', async (existing, calls) => {
    const store = await setUp({ SCR_ENABLE: 1 })
    install.mockResolvedValueOnce({
      outcome: 'failed',
      error: { kind: 'vehicle', error: { kind: 'exists' } },
    })
    void store.start()
    await settle()
    expect(store.job).toMatchObject({ asks: true, running: false, failure: null })
    expect(actions()).toEqual([])
    void store.start({ existing })
    await settle()
    expect(install.mock.calls).toEqual(calls)
    expect(store.job).toBeNull()
    expect(values.QUIK_ENABLE).toBe(1)
  })

  it('says when the drone has too little memory for the script', async () => {
    const store = await setUp({ SCR_ENABLE: 1, SCR_HEAP_SIZE: 44032 })
    onScripts = () => say('Lua: Insufficent memory loading VTOL-quicktune.lua')
    void store.start()
    await settle()
    expect(store.job).toMatchObject({ stage: 'restart', running: false })
    expect(store.job?.failure).toContain('44032')
  })

  it('does nothing on an armed drone, and stops when it does not come back', async () => {
    const store = await setUp({ SCR_ENABLE: 0 })
    setVehicle({ armed: true })
    await store.start()
    expect(store.job?.failure).toContain('armed')
    expect(values.SCR_ENABLE).toBe(0)
    setVehicle({ armed: false })
    void store.start()
    await flushPromises()
    setVehicle({ stale: true })
    // The reboot is seen, but the drone stays silent.
    await settle()
    expect(store.job).toMatchObject({ stage: 'scripting', running: false })
    expect(install).not.toHaveBeenCalled()
  })

  it('reboots after it replaced a script that ran, and says so before', async () => {
    const store = await setUp({ SCR_ENABLE: 1, QUIK_ENABLE: 1 })
    expect(store.reboots({ again: true })).toBe(true)
    expect(store.reboots({ existing: 'keep' })).toBe(false)
    void store.start({ again: true })
    await settle()
    expect(actions()).toEqual(['reboot', 'restart_scripts'])
    expect(store.job).toBeNull()
  })

  it.each([
    ['stops with an error', () => say('Lua: could not add param table'), 'could not add param table'],
    ['says nothing', () => {}, 'did not say'],
  ])('does not take old parameters for a running script when it %s', async (_, scripts, text) => {
    const store = await setUp({ SCR_ENABLE: 1, QUIK_ENABLE: 1 })
    onScripts = scripts
    void store.start({ again: true })
    await settle()
    expect(store.job).toMatchObject({ stage: 'restart', running: false, asks: true })
    expect(store.job?.failure).toContain(text)
    // Another try can replace the file again.
    onScripts = loaded
    void store.start({ existing: 'replace' })
    await settle()
    expect(install.mock.calls).toEqual([
      [1, false],
      [1, true],
    ])
    expect(store.job).toBeNull()
  })

  it('offers to replace a kept file that does not start', async () => {
    const store = await setUp({ SCR_ENABLE: 1 })
    onScripts = () => {}
    void store.start({ existing: 'keep' })
    await settle()
    expect(install).not.toHaveBeenCalled()
    expect(store.job).toMatchObject({ asks: true, stored: false })
  })

  it('lets no batch of values start beside it', async () => {
    const store = await setUp({ SCR_ENABLE: 0 })
    void store.start()
    await flushPromises()
    expect(useParamsStore().taskRunning).toBe(true)
    await settle()
    expect(useParamsStore().taskRunning).toBe(false)
  })
})
