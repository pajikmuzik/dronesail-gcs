import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'

const api = vi.hoisted(() => ({
  logOpenSaved: vi.fn(),
  logExport: vi.fn(),
  logClose: vi.fn(async () => undefined),
}))
vi.mock('@/services/logsApi', () => api)

const { useLogViewStore } = await import('@/stores/logView')
const { default: LogExport } = await import('./LogExport.vue')

const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)]
const byText = (selector: string, text: string) =>
  all(selector).find((e) => e.textContent?.trim().startsWith(text))!

async function openExport() {
  const wrapper = mountWithApp(LogExport, {
    props: { messages: logSummary().messages },
    attachTo: document.body,
  })
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 7, summary: logSummary() })
  await view.openSaved({ file_name: 'flight.bin' } as never, 'saved')
  await wrapper.get('[data-testid="log-export"]').trigger('click')
  await flushPromises()
  return { wrapper, view }
}

enableAutoUnmount(afterEach)

describe('LogExport', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    api.logExport.mockResolvedValue({ outcome: 'saved', file_name: 'a.csv', rows: 3 })
  })

  it('saves the plotted fields of the whole log', async () => {
    await openExport()
    byText('button', 'Save').click()
    await flushPromises()
    const request = api.logExport.mock.calls[0]![0]
    expect(request).toMatchObject({ log_id: 7, window: null, file_stem: 'flight' })
    expect(request.content.fields).toContainEqual({ message: 'ATT', field: 'Roll' })
  })

  it('saves the visible part of one message', async () => {
    const { view } = await openExport()
    view.show(10, 30)
    await flushPromises()
    byText('button', 'One message').click()
    byText('button', 'Visible part').click()
    await flushPromises()
    const radios = all('[role="radiogroup"] [role="radio"]').filter((e) =>
      /samples/.test(e.textContent ?? ''),
    )
    expect(radios.map((r) => r.textContent?.trim().split(/\d/)[0])).toEqual(['ATT', 'POS', 'VIBE'])
    radios[1]!.click()
    await flushPromises()
    expect(radios[1]!.getAttribute('aria-checked')).toBe('true')
    byText('button', 'Save').click()
    await flushPromises()
    expect(api.logExport.mock.calls[0]![0]).toMatchObject({
      content: { kind: 'message', message: 'POS' },
      window: { start_s: 10, end_s: 30 },
    })
  })
})
