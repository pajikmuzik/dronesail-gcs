import { afterEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'

const api = vi.hoisted(() => ({ logOpenSaved: vi.fn(), logClose: vi.fn(async () => undefined) }))
vi.mock('@/services/logsApi', () => api)
// jsdom has no layout: every row is in view.
vi.mock('@/composables/useVirtualRows', async () => {
  const { computed } = await import('vue')
  return {
    useVirtualRows: (_: unknown, count: { value: number }) => ({
      range: computed(() => ({ start: 0, end: count.value })),
      totalHeight: 0,
      offset: 0,
      reset: () => {},
    }),
  }
})

const { MAX_FIELDS, useLogViewStore } = await import('@/stores/logView')
const { default: FieldPicker } = await import('./FieldPicker.vue')
const { default: EventList } = await import('./EventList.vue')

async function openLog() {
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 1, summary: logSummary() })
  await view.openSaved({ file_name: 'flight.bin' } as never, 'saved')
  await flushPromises()
  return view
}

enableAutoUnmount(afterEach)

describe('FieldPicker', () => {
  it('plots a field, up to the limit', async () => {
    const wrapper = mountWithApp(FieldPicker, { props: { messages: logSummary().messages } })
    const view = await openLog()
    view.clearFields()
    await flushPromises()
    await wrapper.get('[data-testid="log-message-ATT"]').trigger('click')
    const boxes = () => wrapper.findAll('[role="checkbox"]')
    const wanted = boxes().slice(0, MAX_FIELDS)
    for (const box of wanted) await box.trigger('click')
    expect(view.plotted).toHaveLength(Math.min(MAX_FIELDS, 6))
    await wrapper.get('[data-testid="log-message-POS"]').trigger('click')
    // One more does not fit; those plotted can still be taken off.
    expect(view.full).toBe(true)
    const pos = wrapper.get('[data-testid="log-field-POS.RelHomeAlt"]')
    expect(pos.attributes('disabled')).toBeDefined()
    await boxes()[0]!.trigger('click')
    expect(pos.attributes('disabled')).toBeUndefined()
    expect(boxes()[0]!.attributes('aria-checked')).toBe('false')
  })

  it('says when nothing is found', async () => {
    const wrapper = mountWithApp(FieldPicker, { props: { messages: logSummary().messages } })
    await wrapper.get('input').setValue('xyz')
    expect(wrapper.text()).toContain('xyz')
    expect(wrapper.findAll('[data-testid^="log-message-"]')).toHaveLength(0)
  })
})

describe('EventList', () => {
  const story = [
    { time_s: 0, kind: 'mode' as const, number: 4, name: 'GUIDED' },
    { time_s: 30, kind: 'mode' as const, number: 6, name: 'RTL' },
  ]

  it('marks the latest entry and goes to a tapped one', async () => {
    const wrapper = mountWithApp(EventList, { props: { story: story as never } })
    const view = await openLog()
    view.seek(10)
    await flushPromises()
    const rows = wrapper.findAll('ol button')
    expect(rows.map((r) => r.attributes('aria-current'))).toEqual(['true', undefined])
    await rows[1]!.trigger('click')
    expect(view.time).toBe(30)
    expect(rows[1]!.attributes('aria-current')).toBe('true')
  })
})
