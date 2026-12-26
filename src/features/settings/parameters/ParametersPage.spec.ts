import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamList, ParamResult } from '@/services/paramsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import ParametersPage from './ParametersPage.vue'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
const get = vi.fn<(id: number) => Promise<ParamResult>>()
vi.mock('@/services/paramsApi', () => ({
  paramsDownload: (id: number) => download(id),
  paramsGet: (id: number) => get(id),
  paramsExport: vi.fn(),
  paramsSet: vi.fn(),
  paramsImport: vi.fn(),
  paramMetaGet: () => Promise.resolve({ outcome: 'failed', error: { kind: 'no_vehicle' } }),
  paramMetaDownload: vi.fn(),
}))

function paramList(revision = 0, value = 5200): ParamList {
  return {
    system_id: 1,
    params: [
      { name: 'BATT_CAPACITY', value, param_type: 'int32', index: 0, default_value: 3300 },
      { name: 'ATC_RAT_RLL_P', value: 0.135, param_type: 'float', index: 1, default_value: 0.135 },
    ],
    source: 'ftp',
    has_defaults: true,
    revision,
    duration_ms: 11,
  }
}

/** The values shown in the rows' value fields. */
const values = (wrapper: ReturnType<typeof mountWithApp>) =>
  wrapper.findAll<HTMLInputElement>('[data-testid="param-value"]').map((i) => i.element.value)

function mountWith(v: VehicleInfo | null) {
  const wrapper = mountWithApp(ParametersPage)
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
  return wrapper
}

describe('ParametersPage', () => {
  beforeEach(() => {
    download.mockReset()
    get.mockReset()
  })

  it('asks for a vehicle when none is connected', async () => {
    const wrapper = mountWith(null)
    await flushPromises()
    expect(wrapper.text()).toContain('No vehicle connected')
    expect(download).not.toHaveBeenCalled()
  })

  it('downloads once and shows the list with changed values marked', async () => {
    download.mockResolvedValue({ outcome: 'done', list: paramList() })
    const wrapper = mountWith(vehicle())
    await flushPromises()
    expect(download).toHaveBeenCalledTimes(1)
    expect(wrapper.text()).toContain('2 parameters')
    expect(wrapper.text()).toContain('1 changed from default')
    expect(wrapper.text()).toContain('Read as one file in 11 ms')
    const rows = wrapper.findAll('[role="row"][aria-rowindex]').slice(1)
    expect(rows.map((r) => r.findAll('[role="cell"]')[1]!.text())).toEqual([
      'ATC_RAT_RLL_P',
      'BATT_CAPACITYchanged from default',
    ])

    await wrapper.find('[data-testid="param-search"]').setValue('batt')
    expect(wrapper.findAll('[role="row"]').length).toBe(2) // header + one row
  })

  it('has Download first in the row of actions', async () => {
    const wrapper = mountWith(null)
    await flushPromises()
    const names = wrapper.findAll('header button').map((button) => button.attributes('aria-label'))
    expect(names[0]).toBe('Download parameters')
    expect(names).toHaveLength(4)
  })

  it('fetches the list again when the vehicle reports a new revision', async () => {
    download.mockResolvedValue({ outcome: 'done', list: paramList() })
    get.mockResolvedValue({ outcome: 'done', list: paramList(1, 6000) })
    const wrapper = mountWith(vehicle())
    await flushPromises()
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link()],
      vehicles: [vehicle({ param_revision: 1 })],
    }
    await flushPromises()
    expect(get).toHaveBeenCalledWith(1)
    expect(values(wrapper)).toContain('6000')
  })

  it('keeps the newer list when an older fetch answers late', async () => {
    download.mockResolvedValue({ outcome: 'done', list: paramList() })
    const wrapper = mountWith(vehicle())
    await flushPromises()
    let answerFirst: (r: ParamResult) => void = () => {}
    get
      .mockReturnValueOnce(new Promise((resolve) => (answerFirst = resolve)))
      .mockResolvedValueOnce({ outcome: 'done', list: paramList(2, 7000) })
    const gcs = useGcsStore()
    gcs.snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ param_revision: 1 })] }
    await flushPromises()
    gcs.snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ param_revision: 2 })] }
    await flushPromises()
    expect(values(wrapper)).toContain('7000')
    answerFirst({ outcome: 'done', list: paramList(1, 6000) })
    await flushPromises()
    expect(values(wrapper)).toContain('7000')
    expect(values(wrapper)).not.toContain('6000')
  })

  it('shows a loading state, not an empty table, during the first download', async () => {
    download.mockReturnValue(new Promise(() => {}))
    const wrapper = mountWith(vehicle({ param_transfer: { stage: 'ftp', done: 0, total: null } }))
    await flushPromises()
    expect(wrapper.text()).toContain('Downloading parameters')
    expect(wrapper.text()).not.toContain('No parameters yet.')
    expect(wrapper.find('[role="table"]').exists()).toBe(false)
  })

  it('shows a failed refresh while the old list stays on the page', async () => {
    download.mockResolvedValueOnce({ outcome: 'done', list: paramList() })
    const wrapper = mountWith(vehicle())
    await flushPromises()
    download.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'link_lost' } })
    await wrapper
      .findAll('button')
      .find((b) => b.text() === 'Download parameters')!
      .trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain('2 parameters')
    expect(wrapper.text()).toContain('The link closed during the download.')
    expect(wrapper.text()).not.toContain('Read as one file')
  })

  it('shows why a download failed', async () => {
    download.mockResolvedValue({ outcome: 'failed', error: { kind: 'timed_out', received: 10, total: 900 } })
    const wrapper = mountWith(vehicle())
    await flushPromises()
    expect(wrapper.text()).toContain('The vehicle stopped answering after 10 of 900 parameters.')
  })
})
