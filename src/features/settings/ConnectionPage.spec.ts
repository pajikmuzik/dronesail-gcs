import { describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { emptySnapshot } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { mountWithApp } from '@/test/utils'
import { link, vehicle } from '@/test/gcsFixtures'
import ConnectionPage from './ConnectionPage.vue'

describe('ConnectionPage', () => {
  it('lets you add another link while connected, and holds forwarding', async () => {
    const wrapper = mountWithApp(ConnectionPage)
    useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
    await nextTick()
    expect(wrapper.find('[data-testid="link-1"]').exists()).toBe(true)
    const submit = wrapper.findAll('button[type="submit"]').map((b) => b.text())
    expect(submit).toContain('Add link')
    expect(wrapper.find('[data-testid="outputs-section"]').exists()).toBe(true)
  })
})
