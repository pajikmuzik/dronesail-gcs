import { describe, expect, it } from 'vitest'
import IconButton from './IconButton.vue'
import { mountWithApp } from '@/test/utils'

describe('IconButton', () => {
  it('is square with small corners by default', () => {
    const classes = mountWithApp(IconButton, { props: { label: 'Close' } })
      .find('button')
      .classes()
    expect(classes).toContain('rounded-sm')
    expect(classes).not.toContain('rounded-pill')
  })

  it('is fully round in pill containers, with no square radius left to win', () => {
    const classes = mountWithApp(IconButton, { props: { label: 'Settings', shape: 'round' } })
      .find('button')
      .classes()
    expect(classes).toContain('rounded-pill')
    expect(classes).not.toContain('rounded-sm')
  })
})
