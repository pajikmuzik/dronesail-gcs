import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { useToastStore } from '@/ui/toasts'
import { version } from '../../../package.json'

const api = vi.hoisted(() => ({ openReportPage: vi.fn(), openLogFolder: vi.fn() }))
vi.mock('@/services/supportApi', () => api)
const { default: ReportBugDialog } = await import('./ReportBugDialog.vue')

const at = (id: string) => new DOMWrapper(document.body).find(`[data-testid="${id}"]`)

describe('ReportBugDialog', () => {
  let wrapper: ReturnType<typeof mountWithApp>
  beforeEach(async () => {
    vi.resetAllMocks()
    wrapper = mountWithApp(ReportBugDialog, { props: { open: true }, attachTo: document.body })
    await flushPromises()
  })
  afterEach(() => wrapper.unmount())

  it('says what is public before it leads anywhere', async () => {
    expect(at('report-bug').text()).toContain('Reports are public')
    expect(at('report-bug').text()).toContain(version)
    expect(api.openReportPage).not.toHaveBeenCalled()
    await at('open-report-page').trigger('click')
    await at('open-log-folder').trigger('click')
    expect(api.openReportPage).toHaveBeenCalledOnce()
    expect(api.openLogFolder).toHaveBeenCalledOnce()
  })

  it('says so when the browser does not open', async () => {
    api.openReportPage.mockRejectedValue({ kind: 'io', message: 'no browser' })
    await at('open-report-page').trigger('click')
    await flushPromises()
    expect(useToastStore().items[0]).toMatchObject({ tone: 'bad', description: 'no browser' })
  })
})
