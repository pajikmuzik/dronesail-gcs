/**
 * Must be the first import of `main.ts`.
 *
 * On Linux without a language set (`LANG=C`), WebKitGTK reports the language
 * "C". That is no valid language tag, so `Intl` throws on it. uPlot passes it
 * on while it is being loaded, and the window stayed empty.
 */
const FALLBACK = 'en-US'

function isValid(tag: string): boolean {
  try {
    return Intl.getCanonicalLocales(tag).length > 0
  } catch {
    return false
  }
}

if (!isValid(navigator.language)) {
  const languages = navigator.languages.filter(isValid)
  if (languages.length === 0) languages.push(FALLBACK)
  Object.defineProperty(navigator, 'language', { configurable: true, value: languages[0] })
  Object.defineProperty(navigator, 'languages', { configurable: true, value: languages })
}
