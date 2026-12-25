import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { mountWithApp } from '@/test/utils'
import { useToastStore } from '@/ui'
import { CHECK_EVERY_MS, useRestartNotice } from './useRestartNotice'

const due = vi.fn<() => Promise<boolean | null>>()
vi.mock('@/services/startApi', () => ({ restartDueForGraphics: () => due() }))

const Host = defineComponent({
  setup() {
    useRestartNotice()
    return () => h('div')
  },
})

beforeEach(() => {
  vi.useFakeTimers()
  due.mockReset()
})
afterEach(() => vi.useRealTimers())

it('says once that the app should be started again, and keeps it on screen', async () => {
  due.mockResolvedValueOnce(false).mockResolvedValue(true)
  const wrapper = mountWithApp(Host)
  await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS)
  expect(useToastStore().items).toHaveLength(0)
  await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS * 5)
  expect(due).toHaveBeenCalledTimes(2)
  expect(useToastStore().items).toHaveLength(1)
  wrapper.unmount()
})

it('stops asking on a computer without the fault', async () => {
  due.mockResolvedValue(null)
  const wrapper = mountWithApp(Host)
  await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS * 5)
  expect(due).toHaveBeenCalledTimes(1)
  expect(useToastStore().items).toHaveLength(0)
  wrapper.unmount()
})
