import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { vehicle } from '@/test/gcsFixtures'
import { useGcsStore } from '@/stores/gcs'
import { attitudeFeed } from './attitudeFeed'
import Hud from './Hud.vue'

enableAutoUnmount(afterEach)
beforeEach(() => {
  vi.useFakeTimers()
})
afterEach(() => {
  attitudeFeed.select(null)
  vi.useRealTimers()
})

const push = (roll_rad: number) => attitudeFeed.push([{ system_id: 1, roll_rad, pitch_rad: 0, yaw_rad: 0 }])

describe('Hud', () => {
  it('draws only while the attitude moves, and still tells when it is old', async () => {
    const frames = vi.spyOn(globalThis, 'requestAnimationFrame')
    const wrapper = mountWithApp(Hud)
    useGcsStore().snapshot = { ...useGcsStore().snapshot, vehicles: [vehicle()] }
    await flushPromises()
    attitudeFeed.select(1)
    await vi.advanceTimersByTimeAsync(500)
    const idle = frames.mock.calls.length
    await vi.advanceTimersByTimeAsync(5000)
    expect(frames.mock.calls.length).toBe(idle)

    push(0)
    await vi.advanceTimersByTimeAsync(50)
    push(0.5)
    await vi.advanceTimersByTimeAsync(300)
    expect(wrapper.find('g[transform^="rotate(-28.6"]').exists()).toBe(true)
    expect(wrapper.text()).not.toContain('Attitude data is stale')
    const drawn = frames.mock.calls.length
    expect(drawn).toBeGreaterThan(idle)

    await vi.advanceTimersByTimeAsync(1000)
    expect(frames.mock.calls.length).toBe(drawn)
    expect(wrapper.find('svg').classes()).toContain('grayscale')
    push(0.5)
    await vi.advanceTimersByTimeAsync(20)
    expect(wrapper.find('svg').classes()).not.toContain('grayscale')

    // Noise is not drawn; a slow turn made of equally small steps is.
    for (let i = 0; i < 10; i++) {
      push(0.5 + (i % 2) * 0.001)
      await vi.advanceTimersByTimeAsync(50)
    }
    expect(frames.mock.calls.length).toBe(drawn)
    for (let i = 0; i < 10; i++) {
      push(0.5 + i * 0.001)
      await vi.advanceTimersByTimeAsync(50)
    }
    expect(frames.mock.calls.length).toBeGreaterThan(drawn)
  })
})
