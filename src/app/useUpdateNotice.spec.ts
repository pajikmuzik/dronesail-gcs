import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick } from 'vue'
import { enableAutoUnmount } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { useUpdatesStore } from '@/stores/updates'
import { useToastStore } from '@/ui'
import type { UpdateBlocker } from '@/services/updatesApi'
import { useUpdateNotice } from './useUpdateNotice'

const push = vi.fn()
vi.mock('vue-router', () => ({ useRouter: () => ({ push }) }))
enableAutoUnmount(afterEach)

const Host = defineComponent({
  setup() {
    useUpdateNotice()
    return () => h('div')
  },
})

describe('useUpdateNotice', () => {
  beforeEach(() => {
    push.mockReset()
    mountWithApp(Host)
  })

  async function offer(version: string | null, blocker: UpdateBlocker | null = null) {
    useUpdatesStore().state = {
      status: version === null ? { state: 'up_to_date' } : { state: 'available', version },
      blocker,
      way: 'in_app',
    }
    await nextTick()
  }
  const titles = () => useToastStore().items.map((toast) => toast.title)

  it('says once that there is a new version and leads to the page', async () => {
    await offer(null)
    expect(titles()).toEqual([])
    await offer('0.1.1')
    expect(titles()).toEqual(['Version 0.1.1 is available'])
    useToastStore().items[0]!.action!.run()
    expect(push).toHaveBeenCalledWith({
      name: 'settings',
      params: { category: 'preferences', tab: 'about' },
    })
  })

  it('offers nothing while a vehicle is armed', async () => {
    await offer('0.1.1', 'armed')
    expect(titles()).toEqual([])
    await offer('0.1.1')
    expect(titles()).toHaveLength(1)
    await offer('0.1.1', 'armed')
    expect(titles()).toEqual([])
    await offer('0.1.1')
    expect(titles()).toHaveLength(1)
  })

  it('does not come back when the pilot closed it, except for a newer version', async () => {
    await offer('0.1.1')
    useToastStore().dismiss(useToastStore().items[0]!.id)
    await offer('0.1.1', 'armed')
    await offer('0.1.1')
    expect(titles()).toEqual([])
    await offer('0.1.2')
    expect(titles()).toEqual(['Version 0.1.2 is available'])
  })

  it('is not needed for someone who has the page open', async () => {
    const updates = useUpdatesStore()
    updates.pageOpen = true
    await offer('0.1.1')
    expect(titles()).toEqual([])
    updates.pageOpen = false
    await nextTick()
    expect(titles()).toEqual([])
  })
})
