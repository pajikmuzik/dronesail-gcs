import type { RouteMeta } from 'vue-router'

/** The columns of the log view: its plots get more room than its map. */
export const LOG_COLUMNS = 'minmax(0, 1.9fr) minmax(0, 1fr)'
/** Left edge of the log view's map: page edge, plots (1.9 of 2.9 parts), gap. */
const LOG_MAP_LEFT = '1.5rem + (100vw - 2.25rem) * 1.9 / 2.9'
/** From the map's right edge to the left of its buttons, with a gap. */
const MAP_BUTTONS = '4rem'
/** On the map, inside its edge: page edge (0.75rem) and a gap. */
const MAP_TOP = '1.25rem'

export interface ToastPlace {
  top: string
  left: string
  right: string
}

/**
 * Where messages appear: at the top left of the map, clear of its buttons, or
 * over the page title in Settings. Nothing to press is there on any page. The
 * right corner has the buttons of most pages, and the bottom has the dock and
 * the motor test's Stop.
 */
export function toastPlace(mode: RouteMeta['mode'] | undefined): ToastPlace {
  switch (mode) {
    case 'settings':
      return { top: '0.5rem', left: 'calc(var(--settings-nav) + 1rem)', right: '1rem' }
    case 'log':
      return { top: MAP_TOP, left: `calc(${LOG_MAP_LEFT} + 0.5rem)`, right: `calc(0.75rem + ${MAP_BUTTONS})` }
    case 'area':
      return { top: MAP_TOP, left: '1.25rem', right: `calc(var(--panel-right) + 1.5rem + ${MAP_BUTTONS})` }
    default:
      return {
        top: MAP_TOP,
        left: 'calc(var(--panel-left) + 2rem)',
        right: `calc(var(--panel-right) + 1.5rem + ${MAP_BUTTONS})`,
      }
  }
}
