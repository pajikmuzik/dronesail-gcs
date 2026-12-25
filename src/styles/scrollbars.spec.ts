import { describe, expect, it } from 'vitest'

/** Every component, with its text. (Vitest leaves CSS files empty.) */
const sources = import.meta.glob<string>('/src/**/*.vue', {
  query: '?raw',
  import: 'default',
  eager: true,
})
const files = Object.entries(sources).map(([file, text]) => ({
  file,
  text: text.replace(/\/\*[\s\S]*?\*\//g, ''),
}))
const using = (pattern: RegExp) => files.filter((f) => pattern.test(f.text)).map((f) => f.file)

/**
 * A scrollbar must never lie on top of the content (maintainer, 2026-12-22). The
 * global style in `main.css` gives it room of its own; these rules keep it
 * working in everything added later.
 */
describe('scrollbars', () => {
  it('looks at the real files', () => {
    expect(files.length).toBeGreaterThan(80)
    expect(using(/scroll-y/).length).toBeGreaterThan(8)
  })

  it('scroll vertically only through scroll-y, which keeps the room', () => {
    expect(using(/\boverflow-(y-)?(auto|scroll)\b/)).toEqual([])
  })

  it('never use what turns the global style off or does nothing in WebKit', () => {
    expect(using(/scrollbar-(width|color|gutter)|\[scrollbar/)).toEqual([])
  })
})
