import { describe, expect, it } from 'vitest'
import { toastPlace } from './toastPlace'

describe('toastPlace', () => {
  it('puts messages beside the menu in Settings', () => {
    expect(toastPlace('settings').left).toContain('--settings-nav')
  })

  it.each(['live', 'plan'] as const)('keeps messages between the side panels in %s', (mode) => {
    const place = toastPlace(mode)
    expect(place.left).toContain('--panel-left')
    expect(place.right).toContain('--panel-right')
  })

  it('has a place before the first page is open', () => {
    expect(toastPlace(undefined)).toEqual(toastPlace('live'))
  })
})
