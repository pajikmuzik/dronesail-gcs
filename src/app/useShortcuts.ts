import { onBeforeUnmount, onMounted } from 'vue'

export type ShortcutMap = Record<string, (event: KeyboardEvent) => void>

/**
 * Global single-key shortcuts (L, P, C, ",", Esc). They are ignored while the
 * user types in a field or has an open list (which takes letters to jump to
 * an option, and Esc to close) and behind a dialog (`AppDialog`), and plain keys are ignored with Ctrl/Alt so they
 * never clash with OS or editing shortcuts. Cmd/Ctrl+"," also opens Settings
 * (the usual macOS convention).
 */
export function useShortcuts(map: ShortcutMap) {
  function isTyping(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false
    return (
      target.isContentEditable ||
      ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName) ||
      target.getAttribute('role') === 'spinbutton' ||
      target.closest('[role="listbox"]') !== null
    )
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || isTyping(event.target)) return
    if (document.querySelector('[data-modal]')) return
    const isSettingsCombo = event.key === ',' && (event.metaKey || event.ctrlKey)
    if (!isSettingsCombo && (event.metaKey || event.ctrlKey || event.altKey)) return
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key
    const handler = map[key]
    if (handler) {
      handler(event)
    }
  }

  onMounted(() => window.addEventListener('keydown', onKeydown))
  onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
}
