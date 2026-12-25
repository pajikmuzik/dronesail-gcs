import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { flushPromises } from '@vue/test-utils'
import { nextTick } from 'vue'
import { emptySnapshot } from '@/services/gcsApi'
import { paramsImport } from '@/services/paramsApi'
import type { ParamList, ParamResult, ParamSetResult } from '@/services/paramsApi'
import type { Settings } from '@/services/settingsApi'
import { useToastStore } from '@/ui/toasts'
import { useSettingsStore } from './settings'
import { link, vehicle, showFirstActive } from '@/test/gcsFixtures'
import { useGcsStore } from './gcs'
import { useParamMetaStore } from './paramMeta'
import { useParamsStore } from './params'

const get = vi.fn<(id: number) => Promise<ParamResult>>(() => new Promise(() => {}))
const download = vi.fn<(id: number) => Promise<ParamResult>>()
const set = vi.fn<(id: number, name: string, value: number, held: boolean) => Promise<ParamSetResult>>()
const save = vi.fn<(s: Settings) => Promise<Settings>>((s) => Promise.resolve({ ...s }))
vi.mock('@/services/settingsApi', async (original) => ({
  ...(await original<typeof import('@/services/settingsApi')>()),
  saveSettings: (s: Settings) => save(s),
}))
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsGet: (id: number) => get(id),
  paramsExport: vi.fn(),
  paramsSet: (id: number, name: string, value: number, held: boolean) => set(id, name, value, held),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

const written: ParamSetResult = {
  outcome: 'done',
  param: { name: 'BATT_CAPACITY', value: 4000, param_type: 'int32', index: 0, default_value: 3300 },
}

describe('params store writes', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    set.mockReset()
    download.mockReset()
    get.mockReset()
    get.mockImplementation(() => new Promise(() => {}))
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
  })

  it('says whether the pilot held the button, and keeps the draft of a write refused while armed', async () => {
    set.mockResolvedValue({ outcome: 'failed', error: { kind: 'armed' } })
    const params = useParamsStore()
    params.setDraft('BATT_CAPACITY', '4000')
    expect(await params.write('BATT_CAPACITY', 4000)).toEqual({ kind: 'armed' })
    expect(set).toHaveBeenLastCalledWith(1, 'BATT_CAPACITY', 4000, false)
    expect(params.drafts.get('BATT_CAPACITY')).toBe('4000')
    expect(params.failed.has('BATT_CAPACITY')).toBe(true)

    set.mockResolvedValue(written)
    expect(await params.write('BATT_CAPACITY', 4000, { held: true })).toBeNull()
    expect(set).toHaveBeenLastCalledWith(1, 'BATT_CAPACITY', 4000, true)
  })

  it('refuses a second write while one is running', async () => {
    let answer: (r: ParamSetResult) => void = () => {}
    set.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const params = useParamsStore()

    const first = params.write('BATT_CAPACITY', 4000)
    expect(await params.write('BATT_LOW_VOLT', 10.5)).toEqual({ kind: 'busy' })
    expect(set).toHaveBeenCalledTimes(1)

    answer(written)
    expect(await first).toBeNull()
    expect(params.writing).toBeNull()
  })

  it('marks a draft whose write failed until its text changes', async () => {
    set.mockResolvedValue({ outcome: 'failed', error: { kind: 'rejected' } } as ParamSetResult)
    const params = useParamsStore()
    params.setDraft('BATT_CAPACITY', '4000')

    await params.write('BATT_CAPACITY', 4000)
    expect(params.failed.has('BATT_CAPACITY')).toBe(true)
    expect(params.drafts.get('BATT_CAPACITY')).toBe('4000')

    params.setDraft('BATT_CAPACITY', '4100')
    expect(params.failed.has('BATT_CAPACITY')).toBe(false)

    set.mockResolvedValue(written)
    await params.write('BATT_CAPACITY', 4100)
    expect(params.failed.has('BATT_CAPACITY')).toBe(false)
    expect(params.drafts.has('BATT_CAPACITY')).toBe(false)
  })
})

const list = (system_id: number): ParamList => ({
  system_id,
  params: [{ name: 'BATT_CAPACITY', value: 3300, param_type: 'int32', index: 0, default_value: 3300 }],
  source: 'ftp',
  has_defaults: true,
  revision: 1,
  duration_ms: 5,
})

describe('params store and vehicle switches', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    set.mockReset()
    download.mockReset()
    get.mockReset()
    get.mockImplementation(() => new Promise(() => {}))
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
  })

  const switchTo = (system_id: number) => {
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ system_id })],
    }
  }

  it('leaves the new vehicle’s draft alone when an old write answers late', async () => {
    let answer: (r: ParamSetResult) => void = () => {}
    set.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const params = useParamsStore()
    const pending = params.write('BATT_CAPACITY', 4000)
    switchTo(2)
    await Promise.resolve()
    params.setDraft('BATT_CAPACITY', '5000')
    answer(written)
    await pending
    expect(params.drafts.get('BATT_CAPACITY')).toBe('5000')
  })

  it('does not report a download for a vehicle the pilot switched away from', async () => {
    let answer: (r: ParamResult) => void = () => {}
    download.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const params = useParamsStore()
    const pending = params.download()
    switchTo(2)
    await Promise.resolve()
    answer({ outcome: 'done', list: list(1) })
    expect(await pending).toBe(false)
    expect(useToastStore().items).toHaveLength(0)
  })

  it('says when the latest values could not be read', async () => {
    get.mockResolvedValue({ outcome: 'failed', error: { kind: 'no_link' } } as ParamResult)
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ param_revision: 3 })],
    }
    const params = useParamsStore()
    await vi.waitFor(() => expect(params.refreshFailed).toBe(true))
    get.mockResolvedValue({ outcome: 'done', list: { ...list(1), revision: 4 } })
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ param_revision: 4 })],
    }
    await vi.waitFor(() => expect(params.refreshFailed).toBe(false))
  })
})

describe('params store downloads and stars', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    download.mockReset()
    get.mockReset()
    get.mockImplementation(() => new Promise(() => {}))
    save.mockReset()
    save.mockImplementation((s) => Promise.resolve({ ...s }))
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
  })

  const switchTo = (system_id: number) => {
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ system_id })] }
  }

  it('lets the next vehicle download while the last one’s still runs, and keeps errors apart', async () => {
    let answerFirst: (r: ParamResult) => void = () => {}
    download.mockImplementationOnce(() => new Promise((resolve) => (answerFirst = resolve)))
    download.mockImplementationOnce(() => new Promise(() => {}))
    const params = useParamsStore()
    const first = params.download()
    switchTo(2)
    await Promise.resolve()
    expect(params.downloading).toBe(false)
    void params.download()
    expect(download).toHaveBeenCalledTimes(2)
    expect(download.mock.calls.map((c) => c[0])).toEqual([1, 2])

    answerFirst({ outcome: 'failed', error: { kind: 'no_link' } } as ParamResult)
    await first
    expect(params.lastError).toBeNull()
  })

  it('saves star toggles one after another, so a failed save undoes only its own', async () => {
    const settings = useSettingsStore()
    let failFirst: (e: Error) => void = () => {}
    save.mockImplementationOnce(() => new Promise((_, reject) => (failFirst = reject)))
    const params = useParamsStore()

    const a = params.toggleFavourite('RTL_ALT_M')
    const b = params.toggleFavourite('BATT_CAPACITY')
    await Promise.resolve()
    expect(save).toHaveBeenCalledTimes(1)
    failFirst(new Error('disk full'))
    await a
    await b
    expect(settings.settings.favourite_params).toEqual(['BATT_CAPACITY'])
  })

  it('keeps saving stars after a save that threw', async () => {
    const settings = useSettingsStore()
    const update = vi.spyOn(settings, 'update')
    update.mockRejectedValueOnce(new Error('bug'))
    const params = useParamsStore()
    await expect(params.toggleFavourite('RTL_ALT_M')).rejects.toThrow('bug')
    update.mockRestore()
    await params.toggleFavourite('BATT_CAPACITY')
    expect(settings.settings.favourite_params).toEqual(['BATT_CAPACITY'])
  })

  it('lists no file-only names before the vehicle’s list is there', async () => {
    vi.mocked(paramsImport).mockResolvedValue({
      outcome: 'loaded',
      file: { file_name: 'a.param', entries: [{ name: 'BATT_CAPACITY', value: 5000 }], skipped_lines: [] },
    })
    const params = useParamsStore()
    expect(await params.openFile()).toBe(true)
    expect(params.fileOnly).toEqual([])
  })
})

describe('params store and an outdated list', () => {
  const FLOW = { name: 'FLOW_TYPE', value: 0, param_type: 'int8', index: 0, default_value: 0 } as const
  const show = (patch: Parameters<typeof vehicle>[0]) =>
    (useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle(patch)] })

  beforeEach(async () => {
    setActivePinia(createPinia())
    set.mockReset()
    get.mockReset()
    get.mockImplementation(() => new Promise(() => {}))
    download.mockReset()
    download.mockResolvedValue({ outcome: 'done', list: { ...list(1), params: [FLOW] } })
    show({ param_revision: 1 })
    await useParamsStore().download()
    download.mockClear()
  })

  it('drops the list of a vehicle that disconnected, and reads it again when it is back', async () => {
    const params = useParamsStore()
    expect(params.current).not.toBeNull()
    useGcsStore().snapshot = emptySnapshot()
    await nextTick()
    show({ param_revision: null })
    await nextTick()
    expect(params.current).toBeNull()
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(1)
    await flushPromises()
    expect(params.current).not.toBeNull()
  })

  it('tells the pages when a vehicle was away too briefly to be missed', async () => {
    const params = useParamsStore()
    show({ param_revision: null })
    await nextTick()
    expect(params.current).toBeNull()
    expect(params.outdated).toBe(true)
    params.ensureLoaded()
    await flushPromises()
    expect(download).toHaveBeenCalledTimes(1)
    expect(params.outdated).toBe(false)
  })

  it('reads again after a reboot, once', async () => {
    const params = useParamsStore()
    params.ensureLoaded()
    expect(download).not.toHaveBeenCalled()
    show({ param_revision: 1, reboots: 1 })
    await nextTick()
    expect(params.outdated).toBe(true)
    params.ensureLoaded()
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(1)
    expect(params.outdated).toBe(false)
  })

  it('knows the list as old until the new one is read', async () => {
    const params = useParamsStore()
    expect(params.listFromBefore).toBe(false)
    show({ param_revision: 1, reboots: 1, starting: true })
    await nextTick()
    expect(params.listFromBefore).toBe(true)
    show({ param_revision: 1, reboots: 1 })
    const reading = params.download()
    expect(params.busy).toBe(true)
    expect(params.listFromBefore).toBe(true)
    await reading
    expect(params.listFromBefore).toBe(false)
  })

  it('needs no restart any more once the vehicle restarted by itself', async () => {
    const params = useParamsStore()
    vi.spyOn(useParamMetaStore(), 'of').mockReturnValue({ reboot_required: true } as never)
    set.mockResolvedValue(written)
    await params.write('BATT_CAPACITY', 4000)
    expect(params.pendingReboot).toEqual(['BATT_CAPACITY'])
    show({ param_revision: 1, reboots: 1 })
    await nextTick()
    expect(params.pendingReboot).toEqual([])
  })

  it('waits with it until the vehicle has started', async () => {
    const params = useParamsStore()
    show({ param_revision: 1, reboots: 1, starting: true })
    await nextTick()
    expect(params.outdated).toBe(false)
    params.ensureLoaded()
    expect(download).not.toHaveBeenCalled()
    show({ param_revision: 1, reboots: 1 })
    expect(params.outdated).toBe(true)
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(1)
  })

  it('waits for a vehicle that went silent while it started', async () => {
    const params = useParamsStore()
    show({ param_revision: 1, reboots: 1, starting: true })
    await nextTick()
    show({ param_revision: 1, reboots: 1, stale: true })
    expect(params.outdated).toBe(false)
    show({ param_revision: 1, reboots: 1 })
    expect(params.outdated).toBe(true)
  })

  it('reads again what the pilot read while the vehicle started', async () => {
    const params = useParamsStore()
    show({ param_revision: 1, reboots: 1, starting: true })
    await nextTick()
    await params.download()
    download.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'link_lost' } })
    await params.download()
    show({ param_revision: 1, reboots: 1 })
    expect(params.outdated).toBe(true)
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(3)
    await flushPromises()
    expect(params.outdated).toBe(false)
  })

  it('reads again when the first list was asked for before the uptime was known', async () => {
    const params = useParamsStore()
    let finish: (result: ParamResult) => void = () => {}
    download.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    show({ system_id: 7 })
    params.ensureLoaded()
    show({ system_id: 7, starting: true })
    await nextTick()
    finish({ outcome: 'done', list: { ...list(1), system_id: 7, params: [FLOW] } })
    await flushPromises()
    expect(params.outdated).toBe(false)
    show({ system_id: 7, param_revision: 1 })
    expect(params.outdated).toBe(true)
  })

  it('does not read again by itself while armed', async () => {
    const params = useParamsStore()
    show({ param_revision: 1, reboots: 1, armed: true })
    await nextTick()
    params.ensureLoaded()
    expect(download).not.toHaveBeenCalled()
    show({ param_revision: 1, reboots: 1 })
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(1)
  })

  it('reads again after a reboot that a failed or running download met', async () => {
    const params = useParamsStore()
    download.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'link_lost' } })
    await params.download()
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(1)
    show({ param_revision: 1, reboots: 1 })
    await nextTick()
    // This one is still running when the vehicle reboots once more.
    let finish: (result: ParamResult) => void = () => {}
    download.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)))
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(2)
    show({ param_revision: 1, reboots: 2 })
    await nextTick()
    expect(params.outdated).toBe(false)
    finish({ outcome: 'failed', error: { kind: 'link_lost' } })
    await flushPromises()
    expect(params.outdated).toBe(true)
    params.ensureLoaded()
    expect(download).toHaveBeenCalledTimes(3)
  })

  it('remembers it for a vehicle that is not the active one', async () => {
    const params = useParamsStore()
    const both = (reboots: number, active: 1 | 2) => {
      const one = vehicle({ system_id: 1, param_revision: 1, reboots })
      const two = vehicle({ system_id: 2, param_revision: 1 })
      showFirstActive(active === 1 ? [one, two] : [two, one])
    }
    both(0, 2)
    await nextTick()
    both(1, 2)
    await nextTick()
    expect(params.outdated).toBe(false)
    both(1, 1)
    await nextTick()
    expect(params.outdated).toBe(true)
  })

  it('is outdated when a sensor is turned on, not when its type changes', async () => {
    const params = useParamsStore()
    const answer = (value: number): ParamSetResult => ({ outcome: 'done', param: { ...FLOW, value } })
    set.mockResolvedValueOnce(answer(6))
    await params.write('FLOW_TYPE', 6)
    expect(params.outdated).toBe(true)
    download.mockResolvedValue({ outcome: 'done', list: { ...list(1), params: [{ ...FLOW, value: 6 }] } })
    await params.download()
    expect(params.outdated).toBe(false)
    set.mockResolvedValueOnce(answer(5))
    await params.write('FLOW_TYPE', 5)
    expect(params.outdated).toBe(false)
  })
})
