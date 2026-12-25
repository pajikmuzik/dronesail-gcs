import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount } from '@vue/test-utils'
import { nextTick } from 'vue'
import { mountWithApp } from '@/test/utils'
import type { LogSeries } from '@/services/logsApi'

// jsdom has no canvas: record what the chart is given.
const chart = vi.hoisted(() => ({ setData: vi.fn(), setScale: vi.fn(), setSize: vi.fn(), destroy: vi.fn() }))
vi.mock('uplot', () => ({
  default: Object.assign(
    vi.fn(function () {
      return chart
    }),
    { join: (tables: unknown[][]) => tables[0] },
  ),
}))

const { default: LogChart } = await import('./LogChart.vue')

const field = { message: 'ATT', field: 'Roll', key: 'ATT.Roll', unit: 'deg', plot: 'unit deg', slot: 0 }
const series = (times_s: number[]): LogSeries => ({
  field: { message: 'ATT', field: 'Roll' },
  times_s,
  values: times_s.map(() => 1),
  thinned: false,
  gap_s: 100,
})

/** The plot starts 60 px from the left and is 200 px wide: 2 px for each second. */
async function mountChart(samples: LogSeries | null = series([0, 50, 100])) {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(272)
  const wrapper = mountWithApp(LogChart, {
    attachTo: document.body,
    props: {
      fields: [field],
      series: [samples ?? undefined],
      values: [1.5],
      span: { start_s: 0, end_s: 100 },
      view: { start_s: 0, end_s: 100 },
      time: 25,
      hover: null,
    },
  })
  await nextTick()
  const area = wrapper.get('[data-testid="log-plot-area"]')
  const pointer = (type: string, x: number, pointerType = 'touch', pointerId = 1) => {
    const event = new MouseEvent(type, { clientX: x, button: 0, bubbles: true })
    Object.assign(event, { pointerId, pointerType })
    area.element.dispatchEvent(event)
  }
  return { wrapper, pointer }
}

enableAutoUnmount(afterEach)

describe('LogChart', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    // Made-up pointers can't be captured.
    HTMLElement.prototype.setPointerCapture = () => undefined
  })

  it('goes to the time that was tapped', async () => {
    const { wrapper, pointer } = await mountChart()
    pointer('pointerdown', 160)
    pointer('pointermove', 163)
    pointer('pointerup', 163)
    expect(wrapper.emitted('seek')).toEqual([[50]])
    expect(wrapper.emitted('zoom')).toBeUndefined()
  })

  it('zooms into the part that was dragged over, in either direction', async () => {
    const { wrapper, pointer } = await mountChart()
    pointer('pointerdown', 200)
    pointer('pointermove', 100)
    // A second finger does not disturb the first.
    pointer('pointerdown', 250, 'touch', 2)
    pointer('pointerup', 250, 'touch', 2)
    pointer('pointerup', 100)
    expect(wrapper.emitted('zoom')).toEqual([[20, 70]])
    expect(wrapper.emitted('seek')).toBeUndefined()
  })

  it('forgets a drag that turned into scrolling', async () => {
    const { wrapper, pointer } = await mountChart()
    pointer('pointerdown', 100)
    pointer('pointermove', 150)
    pointer('pointercancel', 150)
    pointer('pointerup', 150)
    expect(wrapper.emitted('zoom')).toBeUndefined()
  })

  it('reads values under a mouse only', async () => {
    const { wrapper, pointer } = await mountChart()
    pointer('pointermove', 100)
    expect(wrapper.emitted('hover')).toBeUndefined()
    pointer('pointermove', 100, 'mouse')
    pointer('pointermove', 9999, 'mouse')
    expect(wrapper.emitted('hover')).toEqual([[20], [100]])
  })

  it('marks the replay time only while it is in view', async () => {
    const { wrapper } = await mountChart()
    expect(wrapper.get('[data-testid="log-time-line"]').attributes('style')).toContain('translateX(110px)')
    await wrapper.setProps({ view: { start_s: 40, end_s: 100 } })
    expect(wrapper.find('[data-testid="log-time-line"]').exists()).toBe(false)
    expect(chart.setScale).toHaveBeenCalledWith('x', { min: 40, max: 100 })
  })

  it('tells loading from a part without values', async () => {
    const { wrapper } = await mountChart(null)
    expect(wrapper.text()).toContain('Reading')
    const part = { start_s: 60, end_s: 100 }
    await wrapper.setProps({ view: part, span: part, series: [series([0, 10])] })
    expect(wrapper.text()).toContain('No values in this part')
    await wrapper.setProps({ series: [series([0, 70])] })
    expect(wrapper.text()).not.toContain('No values in this part')
    // The replay is ahead of the samples: nothing is known about the new part yet.
    await wrapper.setProps({ view: { start_s: 80, end_s: 90 } })
    expect(wrapper.text()).not.toContain('No values in this part')
  })

  it('shows the value and removes a field', async () => {
    const { wrapper } = await mountChart()
    expect(wrapper.text()).toContain('1.500 °')
    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('remove')).toEqual([[field]])
    wrapper.unmount()
    expect(chart.destroy).toHaveBeenCalledOnce()
  })
})
