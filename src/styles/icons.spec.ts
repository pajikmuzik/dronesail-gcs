import { expect, it } from 'vitest'

const sources = import.meta.glob<string>('/src/**/*.vue', { query: '?raw', import: 'default', eager: true })
const using = (text: string) => Object.keys(sources).filter((file) => sources[file]?.includes(text))

it('turns icons only with icon-spin, see main.css', () => {
  expect(using('icon-spin').length).toBeGreaterThan(5)
  expect(using('animate-spin')).toEqual([])
})
