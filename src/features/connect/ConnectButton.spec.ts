import { describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { emptySnapshot } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { mountWithApp } from '@/test/utils'
import { link, vehicle } from '@/test/gcsFixtures'
import ConnectButton from './ConnectButton.vue'

describe('ConnectButton', () => {
  it('reads "Connect" with no link', () => {
    const wrapper = mountWithApp(ConnectButton)
    expect(wrapper.get('[data-testid="connect-button"]').text()).toBe('Connect')
  })

  it('shows the vehicle, mode, armed state and link quality', async () => {
    const wrapper = mountWithApp(ConnectButton)
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ armed: true })] }
    await nextTick()
    const text = wrapper.get('[data-testid="connect-button"]').text()
    expect(text).toContain('Copter')
    expect(text).toContain('LOITER')
    expect(text).toContain('ARMED')
    expect(text).toContain('92%')
  })

  it('shows an unknown mode and quality as nothing rather than a number', async () => {
    const wrapper = mountWithApp(ConnectButton)
    useGcsStore().snapshot = {
      ...emptySnapshot(),
      links: [link({ stats: { ...link().stats, quality_pct: null } })],
      vehicles: [vehicle({ mode_name: null })],
    }
    await nextTick()
    const text = wrapper.get('[data-testid="connect-button"]').text()
    expect(text).toContain('—')
    expect(text).not.toContain('%')
  })

  it('says when the link is lost', async () => {
    const wrapper = mountWithApp(ConnectButton)
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link({ state: 'link_lost' })] }
    await nextTick()
    expect(wrapper.get('[data-testid="connect-button"]').text()).toContain('Link lost')
  })
})
