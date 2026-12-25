import { describe, expect, it } from 'vitest'
import Tile from './Tile.vue'
import { mountWithApp } from '@/test/utils'

describe('Tile', () => {
  it('shows an em dash, not 0, when the value is unknown', () => {
    const wrapper = mountWithApp(Tile, { props: { label: 'Altitude', value: null, unit: 'm' } })
    expect(wrapper.text()).toContain('—')
    expect(wrapper.text()).not.toContain('0')
    // The unit is hidden when there is no value.
    expect(wrapper.text()).not.toContain('m')
    expect(wrapper.attributes('data-empty')).toBe('true')
  })

  it('shows a real zero as a value', () => {
    const wrapper = mountWithApp(Tile, { props: { label: 'Ground speed', value: 0, unit: 'm/s' } })
    expect(wrapper.text()).toContain('0')
    expect(wrapper.text()).toContain('m/s')
    expect(wrapper.attributes('data-empty')).toBeUndefined()
  })

  it('marks values older than the threshold as stale and shows their age', () => {
    const wrapper = mountWithApp(Tile, {
      props: { label: 'Battery', value: '15.8', unit: 'V', ageMs: 8200, staleAfterMs: 2000 },
    })
    expect(wrapper.attributes('data-stale')).toBe('true')
    expect(wrapper.text()).toContain('8 s ago')
  })

  it('does not mark fresh values as stale', () => {
    const wrapper = mountWithApp(Tile, { props: { label: 'Battery', value: '15.8', ageMs: 300 } })
    expect(wrapper.attributes('data-stale')).toBeUndefined()
  })
})
