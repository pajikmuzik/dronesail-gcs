import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import type { LogFieldRef, LogSeries, LogSpan } from '@/services/logsApi'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'

const chart = vi.hoisted(() => ({ setData: vi.fn(), setScale: vi.fn(), setSize: vi.fn(), destroy: vi.fn() }))
vi.mock('uplot', () => ({
  default: Object.assign(
    vi.fn(function () {
      return chart
    }),
    { join: (tables: unknown[][]) => tables[0] },
  ),
}))
const api = vi.hoisted(() => ({
  logSeries: vi.fn(),
  logOpenSaved: vi.fn(),
  logClose: vi.fn(async () => undefined),
}))
vi.mock('@/services/logsApi', () => api)

const { useLogViewStore } = await import('@/stores/logView')
const { default: LogPlots } = await import('./LogPlots.vue')

/** Two samples at the ends of what was asked for. */
const answer = (fields: LogFieldRef[], { start_s, end_s }: LogSpan): LogSeries[] =>
  fields.map((field) => ({
    field,
    times_s: [start_s, end_s],
    values: [start_s, start_s],
    thinned: false,
    gap_s: 2,
  }))

async function mountPlots() {
  const wrapper = mountWithApp(LogPlots, { attachTo: document.body })
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 1, summary: logSummary() })
  await view.openSaved({ file_name: 'flight.bin' } as never, 'saved')
  await flushPromises()
  return { wrapper, view }
}
/** Requests for the plots; those for the values beside the names have no width. */
const plotRequests = () =>
  api.logSeries.mock.calls.map((c) => c[2] as LogSpan).filter((s) => s.end_s > s.start_s)

enableAutoUnmount(afterEach)

describe('LogPlots', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    api.logSeries.mockImplementation(async (_id, fields, span) => answer(fields, span))
  })

  it('shows the values at the replay time, and none that are too old', async () => {
    const { wrapper, view } = await mountPlots()
    view.seek(12)
    await flushPromises()
    expect(wrapper.text()).toContain('ATT.Roll12')
    api.logSeries.mockImplementation(async (_id, fields) => answer(fields, { start_s: 5, end_s: 5 }))
    view.seek(50)
    await flushPromises()
    expect(wrapper.text()).toContain('ATT.Roll—')
  })

  it('draws late answers while the view keeps moving', async () => {
    const { view } = await mountPlots()
    const release: (() => void)[] = []
    api.logSeries.mockImplementation(async (_id, fields, span) => {
      await new Promise<void>((resolve) => release.push(resolve))
      return answer(fields, span)
    })
    view.show(0, 10)
    await flushPromises()
    chart.setData.mockClear()
    // The next part is wanted before the first answer comes.
    view.show(10, 20)
    release.splice(0).forEach((r) => r())
    await flushPromises()
    expect(chart.setData).toHaveBeenCalled()
    expect(plotRequests().at(-1)).toEqual({ start_s: 10, end_s: 20 })
  })

  it('says why there are no plots and tries again', async () => {
    api.logSeries.mockRejectedValue('no memory')
    const { wrapper } = await mountPlots()
    const error = wrapper.get('[data-testid="log-plots-error"]')
    expect(error.text()).toContain('no memory')
    api.logSeries.mockImplementation(async (_id, fields, span) => answer(fields, span))
    await error.get('button').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="log-plots-error"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="log-plot-area"]').exists()).toBe(true)
  })

  it('asks for nothing once the log is closed', async () => {
    const { wrapper, view } = await mountPlots()
    api.logSeries.mockClear()
    view.close()
    view.show(0, 10)
    await flushPromises()
    expect(api.logSeries).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="log-plots-error"]').exists()).toBe(false)
  })
})
