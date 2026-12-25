import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import mainSource from '../main.ts?raw'

function systemLanguage(language: string, languages = [language]) {
  Object.defineProperty(navigator, 'language', { configurable: true, value: language })
  Object.defineProperty(navigator, 'languages', { configurable: true, value: languages })
}

describe('system language', () => {
  beforeEach(() => vi.resetModules())
  afterEach(() => {
    // Back to jsdom's own values, which are on the prototype.
    Reflect.deleteProperty(navigator, 'language')
    Reflect.deleteProperty(navigator, 'languages')
  })

  it('lets uPlot load on a system without a language', async () => {
    systemLanguage('C')
    // What uPlot does while it loads. A failed import can't be tried again.
    expect(() => new Intl.NumberFormat(navigator.language)).toThrow(RangeError)
    await import('./systemLanguage')
    await expect(import('uplot')).resolves.toBeDefined()
    expect(navigator.language).toBe('en-US')
    expect(navigator.languages).toEqual(['en-US'])
  })

  it('takes the next valid language, and leaves a valid one alone', async () => {
    systemLanguage('C', ['C', 'de-DE'])
    await import('./systemLanguage')
    expect(navigator.language).toBe('de-DE')

    vi.resetModules()
    systemLanguage('cs-CZ', ['cs-CZ', 'en'])
    await import('./systemLanguage')
    expect(navigator.languages).toEqual(['cs-CZ', 'en'])
  })

  it('runs before anything else in the app', () => {
    expect(mainSource.match(/^import .*$/m)?.[0]).toBe("import './app/systemLanguage'")
  })
})
