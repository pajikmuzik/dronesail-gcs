import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import type { MissionItem, MissionResult, MissionType, VehicleInfo } from '@/services/gcsApi'
import { emptySnapshot } from '@/services/gcsApi'
import { link, vehicle, showFirstActive } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { usePlanStore } from '@/stores/plan'
import PlanLeftPanel from './PlanLeftPanel.vue'

const upload = vi.fn<(id: number, type: MissionType, items: MissionItem[]) => Promise<MissionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  missionUpload: (id: number, type: MissionType, items: MissionItem[]) => upload(id, type, items),
}))

async function mountWith(v: VehicleInfo) {
  const wrapper = mountWithApp(PlanLeftPanel, { attachTo: document.body })
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [v] }
  usePlanStore().addPoint({ lat: 47.2, lon: 8.6 })
  await flushPromises()
  return wrapper
}

async function hold(element: Element, ms: number) {
  element.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
  vi.advanceTimersByTime(ms)
  await flushPromises()
}

const holdButton = () => document.querySelector('[role="dialog"] button[aria-label*="Hold to write"]')

describe('PlanLeftPanel', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
    upload
      .mockReset()
      .mockImplementation(async (_id, _type, items) => ({ outcome: 'done', items, differences: [] }))
  })
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('writes to a disarmed vehicle at once', async () => {
    const wrapper = await mountWith(vehicle({ armed: false }))
    await wrapper.get('[data-testid="plan-write"]').trigger('click')
    await flushPromises()
    expect(upload).toHaveBeenCalledOnce()
    expect(wrapper.get('[data-testid="plan-status"]').text()).toBe('Same as on the vehicle.')
  })

  it('asks for a hold before writing to an armed vehicle', async () => {
    const wrapper = await mountWith(vehicle({ armed: true }))
    await wrapper.get('[data-testid="plan-write"]').trigger('click')
    await flushPromises()
    expect(upload).not.toHaveBeenCalled()
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('is armed')
    const button = holdButton()
    expect(button).not.toBeNull()
    await hold(button!, 300)
    button!.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }))
    await flushPromises()
    expect(upload).not.toHaveBeenCalled()
    await hold(holdButton()!, 1600)
    expect(upload).toHaveBeenCalledOnce()
  })

  it('drops the question when another vehicle becomes active', async () => {
    const two = vehicle({ system_id: 2, armed: true })
    const wrapper = await mountWith(two)
    await wrapper.get('[data-testid="plan-write"]').trigger('click')
    await flushPromises()
    await hold(holdButton()!, 800)
    showFirstActive([vehicle({ system_id: 1, armed: true }), two])
    await flushPromises()
    vi.advanceTimersByTime(2000)
    await flushPromises()
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(upload).not.toHaveBeenCalled()
  })
})
