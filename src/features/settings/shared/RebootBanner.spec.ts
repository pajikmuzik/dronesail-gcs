import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { mountWithApp } from '@/test/utils'
import RebootBanner from './RebootBanner.vue'

const pending = ref<string[]>([])
const canReboot = ref(true)
vi.mock('./useVehicleReboot', () => ({
  useVehicleReboot: () => ({ pending, canReboot, dialogDescription: ref(''), reboot: vi.fn() }),
}))

describe('RebootBanner', () => {
  beforeEach(() => {
    pending.value = []
    canReboot.value = true
  })

  it('stays hidden while nothing waits for a reboot', () => {
    const wrapper = mountWithApp(RebootBanner)
    expect(wrapper.find('[data-testid="reboot-banner"]').exists()).toBe(false)
  })

  it('names the waiting parameters and offers the reboot', () => {
    pending.value = ['FRAME_CLASS', 'SERIAL2_PROTOCOL']
    const wrapper = mountWithApp(RebootBanner)
    const banner = wrapper.get('[data-testid="reboot-banner"]')
    expect(banner.text()).toContain('Reboot needed for 2 changes')
    expect(banner.text()).toContain('FRAME_CLASS, SERIAL2_PROTOCOL')
    expect(wrapper.get('[data-testid="reboot-banner-button"]').attributes('disabled')).toBeUndefined()
  })

  it('disables the reboot while it is not allowed (armed, stale or no vehicle)', () => {
    pending.value = ['FRAME_CLASS']
    canReboot.value = false
    const wrapper = mountWithApp(RebootBanner)
    const banner = wrapper.get('[data-testid="reboot-banner"]')
    expect(banner.text()).toContain('Reboot needed for 1 change')
    // The reason is visible text, not a hover-only tooltip.
    expect(banner.text()).toContain('Reboot only while disarmed')
    expect(wrapper.get('[data-testid="reboot-banner-button"]').attributes('disabled')).toBeDefined()
  })

  it('keeps its live region mounted so the notice is announced when it appears', async () => {
    const wrapper = mountWithApp(RebootBanner)
    expect(wrapper.find('[role="status"]').exists()).toBe(true)
    pending.value = ['FRAME_CLASS']
    await wrapper.vm.$nextTick()
    expect(wrapper.get('[role="status"]').text()).toContain('FRAME_CLASS')
  })
})
