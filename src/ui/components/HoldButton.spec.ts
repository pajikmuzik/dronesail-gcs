import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import HoldButton from './HoldButton.vue'
import { mountWithApp } from '@/test/utils'

describe('HoldButton', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
  })
  afterEach(() => vi.useRealTimers())

  it('confirms only after being held for the full duration', async () => {
    const wrapper = mountWithApp(HoldButton, { props: { label: 'Stop motors', holdMs: 1500 } })
    await wrapper.trigger('pointerdown')
    vi.advanceTimersByTime(1000)
    expect(wrapper.emitted('confirm')).toBeUndefined()
    vi.advanceTimersByTime(600)
    expect(wrapper.emitted('confirm')).toHaveLength(1)
  })

  it('does not confirm when released early', async () => {
    const wrapper = mountWithApp(HoldButton, { props: { label: 'Stop motors', holdMs: 1500 } })
    await wrapper.trigger('pointerdown')
    vi.advanceTimersByTime(1200)
    await wrapper.trigger('pointerup')
    vi.advanceTimersByTime(2000)
    expect(wrapper.emitted('confirm')).toBeUndefined()
  })

  describe('with a real pointer', () => {
    /** The button is 100 × 44 at 0,0; events outside it reach only the window. */
    function mountHold(disabled = false) {
      const wrapper = mountWithApp(HoldButton, {
        attachTo: document.body,
        props: { label: 'Stop motors', holdMs: 1500, disabled },
      })
      wrapper.element.getBoundingClientRect = () => new DOMRect(0, 0, 100, 44)
      return wrapper
    }
    const pointer = (target: EventTarget, type: string, init: PointerEventInit = {}) =>
      target.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          cancelable: true,
          pointerId: 7,
          clientX: 50,
          clientY: 20,
          ...init,
        }),
      )

    it('cancels when a finger slides off, which sends no pointerleave', () => {
      const wrapper = mountHold()
      pointer(wrapper.element, 'pointerdown', { pointerType: 'touch' })
      vi.advanceTimersByTime(1000)
      // Captured by the button, but outside of it.
      pointer(wrapper.element, 'pointermove', { pointerType: 'touch', clientX: 150 })
      vi.advanceTimersByTime(2000)
      expect(wrapper.emitted('confirm')).toBeUndefined()
      wrapper.unmount()
    })

    it('goes on when the finger moves on the button, or another finger moves elsewhere', () => {
      const wrapper = mountHold()
      pointer(wrapper.element, 'pointerdown', { pointerType: 'touch' })
      pointer(wrapper.element, 'pointermove', { pointerType: 'touch', clientX: 90 })
      pointer(window, 'pointermove', { pointerType: 'touch', pointerId: 8, clientX: 400 })
      pointer(window, 'pointerup', { pointerType: 'touch', pointerId: 8, clientX: 400 })
      vi.advanceTimersByTime(1600)
      expect(wrapper.emitted('confirm')).toHaveLength(1)
      wrapper.unmount()
    })

    it('ignores the right and middle mouse buttons', () => {
      const wrapper = mountHold()
      for (const button of [1, 2]) {
        pointer(wrapper.element, 'pointerdown', { button })
        vi.advanceTimersByTime(2000)
      }
      expect(wrapper.emitted('confirm')).toBeUndefined()
      wrapper.unmount()
    })

    it('opens no context menu, and a long press goes on through it', () => {
      const wrapper = mountHold()
      pointer(wrapper.element, 'pointerdown', { pointerType: 'touch' })
      vi.advanceTimersByTime(600)
      const menu = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
      wrapper.element.dispatchEvent(menu)
      expect(menu.defaultPrevented).toBe(true)
      vi.advanceTimersByTime(1000)
      expect(wrapper.emitted('confirm')).toHaveLength(1)
      wrapper.unmount()
    })

    it('goes on when it is disabled during the hold, and still hears the release', async () => {
      const wrapper = mountHold()
      pointer(wrapper.element, 'pointerdown')
      vi.advanceTimersByTime(500)
      await wrapper.setProps({ disabled: true })
      expect(wrapper.attributes('disabled')).toBeUndefined()
      pointer(window, 'pointerup')
      await wrapper.vm.$nextTick()
      vi.advanceTimersByTime(2000)
      expect(wrapper.emitted('confirm')).toBeUndefined()
      expect(wrapper.attributes('disabled')).toBeDefined()

      await wrapper.setProps({ disabled: false })
      pointer(wrapper.element, 'pointerdown')
      await wrapper.setProps({ disabled: true })
      vi.advanceTimersByTime(1600)
      expect(wrapper.emitted('confirm')).toHaveLength(1)
      wrapper.unmount()
    })

    it('does not start while disabled', () => {
      const wrapper = mountHold(true)
      pointer(wrapper.element, 'pointerdown')
      vi.advanceTimersByTime(2000)
      expect(wrapper.emitted('confirm')).toBeUndefined()
      wrapper.unmount()
    })
  })

  it('can be held with the keyboard', async () => {
    const wrapper = mountWithApp(HoldButton, { props: { label: 'Stop motors', holdMs: 500 } })
    await wrapper.trigger('keydown', { key: ' ' })
    vi.advanceTimersByTime(600)
    expect(wrapper.emitted('confirm')).toHaveLength(1)
  })
})
