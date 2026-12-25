import { afterEach, describe, expect, it } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import type { Param } from '@/services/paramsApi'
import { mountWithApp } from '@/test/utils'
import ParamTable from './ParamTable.vue'

const params = (value: number): Param[] =>
  Array.from({ length: 200 }, (_, i) => ({
    name: `P_${String(i).padStart(3, '0')}`,
    value,
    param_type: 'float' as const,
    index: i,
    default_value: 1,
  }))

function mountTable() {
  return mountWithApp(ParamTable, {
    attachTo: document.body,
    props: {
      rows: params(1),
      hasDefaults: true,
      emptyText: '',
      meta: new Map(),
      favourites: new Set<string>(),
      drafts: new Map(),
      failed: new Set<string>(),
      fileValues: null,
      armed: false,
      writing: null,
      locked: false,
      view: 'all',
    },
  })
}

describe('ParamTable', () => {
  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('keeps the scroll position when values arrive, and goes to the top for a new view', async () => {
    const wrapper = mountTable()
    const scroller = wrapper.get('.scroll-y').element as HTMLElement
    scroller.scrollTop = 2000
    scroller.dispatchEvent(new Event('scroll'))

    // A vehicle update or a write rebuilds the rows with new values.
    await wrapper.setProps({ rows: params(2) })
    await flushPromises()
    expect(scroller.scrollTop).toBe(2000)

    await wrapper.setProps({ view: 'changed' })
    await flushPromises()
    expect(scroller.scrollTop).toBe(0)
  })
})
