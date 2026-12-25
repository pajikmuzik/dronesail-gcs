import { describe, expect, it } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { nextTick } from 'vue'
import { createAppRouter } from '@/app/router'
import { emptySnapshot } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { mountWithApp } from '@/test/utils'
import { link, vehicle } from '@/test/gcsFixtures'
import ConnectPopover from './ConnectPopover.vue'

function mountPopover() {
  const router = createAppRouter()
  const wrapper = mountWithApp(ConnectPopover, { global: { plugins: [router] } })
  return { router, wrapper }
}

describe('ConnectPopover', () => {
  it('offers the form while disconnected, without forwarding', () => {
    const { wrapper } = mountPopover()
    expect(wrapper.find('form').exists()).toBe(true)
    expect(wrapper.find('[data-testid="outputs-section"]').exists()).toBe(false)
  })

  it('shows only the connected link, with no form to add another', async () => {
    const { wrapper } = mountPopover()
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
    await nextTick()
    expect(wrapper.find('form').exists()).toBe(false)
    expect(wrapper.find('[data-testid="link-1"]').exists()).toBe(true)
  })

  it('leads to the advanced connection settings', async () => {
    const { router, wrapper } = mountPopover()
    await wrapper.get('[data-testid="connect-advanced"]').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.fullPath).toBe('/settings/connection')
  })
})
