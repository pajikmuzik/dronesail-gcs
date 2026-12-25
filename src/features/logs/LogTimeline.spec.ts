import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount } from '@vue/test-utils'
import { nextTick } from 'vue'
import { mountWithApp } from '@/test/utils'
import { logSummary } from '@/test/logFixtures'

const api = vi.hoisted(() => ({ logOpenSaved: vi.fn(), logClose: vi.fn(async () => undefined) }))
vi.mock('@/services/logsApi', () => api)

const { useLogViewStore } = await import('@/stores/logView')
const { default: LogTimeline } = await import('./LogTimeline.vue')

async function mountTimeline() {
  const wrapper = mountWithApp(LogTimeline, { attachTo: document.body })
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({ outcome: 'opened', log_id: 1, summary: logSummary() })
  await view.openSaved({ file_name: 'flight.bin' } as never, 'saved')
  await nextTick()
  const track = wrapper.get<HTMLElement>('[data-testid="log-timeline"]')
  vi.spyOn(track.element, 'getBoundingClientRect').mockReturnValue({ left: 100, width: 500 } as DOMRect)
  const pointer = (type: string, x: number) => {
    const event = new MouseEvent(type, { clientX: x, button: 0, bubbles: true })
    Object.assign(event, { pointerId: 1 })
    track.element.dispatchEvent(event)
  }
  return { wrapper, view, track, pointer }
}
const press = (target: EventTarget, key: string) =>
  target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))

enableAutoUnmount(afterEach)

describe('LogTimeline', () => {
  beforeEach(() => {
    // Made-up pointers can't be captured.
    HTMLElement.prototype.setPointerCapture = () => undefined
  })
  afterEach(() => vi.unstubAllGlobals())

  it('moves the replay while dragged, and not after', async () => {
    const { view, pointer } = await mountTimeline()
    pointer('pointermove', 200)
    expect(view.time).toBe(0)
    pointer('pointerdown', 200)
    expect(view.time).toBe(20)
    pointer('pointermove', 9999)
    expect(view.time).toBe(100)
    pointer('pointerup', 9999)
    pointer('pointermove', 200)
    expect(view.time).toBe(100)
  })

  it('waits while the timeline is held', async () => {
    const frames: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f))
    vi.spyOn(performance, 'now').mockReturnValue(1000)
    const { view, pointer } = await mountTimeline()
    view.togglePlay()
    await nextTick()
    // A frame may be dated before the press on Play.
    frames.shift()!(990)
    expect(view.time).toBe(0)
    pointer('pointerdown', 200)
    frames.shift()!(1100)
    expect(view.time).toBe(20)
    pointer('pointerup', 200)
    frames.shift()!(1200)
    expect(view.time).toBeCloseTo(20.1)
  })

  it('is a slider for the keyboard', async () => {
    const { view, track } = await mountTimeline()
    press(track.element, 'ArrowRight')
    press(track.element, 'PageUp')
    expect(view.time).toBeCloseTo(11)
    press(track.element, 'End')
    await nextTick()
    expect(track.attributes('aria-valuenow')).toBe('100')
  })

  it('says mode and armed state at the replay time', async () => {
    const { wrapper, view } = await mountTimeline()
    const state = () => [
      wrapper.get('[data-testid="log-mode"]').text(),
      wrapper.get('[data-testid="log-armed"]').text(),
    ]
    expect(state()).toEqual(['GUIDED', 'Disarmed'])
    view.seek(50)
    await nextTick()
    expect(state()).toEqual(['RTL', 'Armed'])
  })

  it('plays with Space, except on a button', async () => {
    vi.stubGlobal('requestAnimationFrame', () => 1)
    vi.stubGlobal('cancelAnimationFrame', () => undefined)
    const { wrapper, view, track } = await mountTimeline()
    press(track.element, ' ')
    expect(view.playing).toBe(true)
    press(wrapper.get('[data-testid="log-speed"]').element, ' ')
    expect(view.playing).toBe(true)
    press(document.body, ' ')
    expect(view.playing).toBe(false)
  })

  it('does not jump after the page was asleep', async () => {
    const frames: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f))
    vi.stubGlobal('cancelAnimationFrame', () => undefined)
    const { view } = await mountTimeline()
    view.togglePlay()
    await nextTick()
    frames[0]!(performance.now() + 60_000)
    expect(view.time).toBe(0.25)
  })
})
