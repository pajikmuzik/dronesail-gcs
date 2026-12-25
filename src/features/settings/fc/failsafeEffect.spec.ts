import { describe, expect, it } from 'vitest'
import { failsafeAction } from './failsafeEffect'

describe('failsafeAction', () => {
  it('reads the same code differently in each parameter (4.7.1 Copter)', () => {
    expect(failsafeAction('battery', 1)).toBe('land')
    expect(failsafeAction('radio', 1)).toBe('rtl')
    expect(failsafeAction('gcs', 5)).toBe('land')
    expect(failsafeAction('radio', 3)).toBe('land')
    expect(failsafeAction('battery', 5)).toBe('terminate')
  })

  it('says 0 is "warn only" for the battery but "off" for the links', () => {
    expect(failsafeAction('battery', 0)).toBe('warn')
    expect(failsafeAction('radio', 0)).toBe('off')
    expect(failsafeAction('gcs', 0)).toBe('off')
  })

  it('flags the code removed in 4.0 and returns null for unknown codes', () => {
    expect(failsafeAction('radio', 2)).toBe('removed')
    expect(failsafeAction('gcs', 2)).toBe('removed')
    expect(failsafeAction('battery', 8)).toBeNull()
    expect(failsafeAction('battery', 1.5)).toBeNull()
    expect(failsafeAction('radio', -1)).toBeNull()
  })
})
