import type { InjectionKey } from 'vue'

/**
 * Provided by a tabbed Settings category (ADR 0008): pages shown inside a
 * tab step their header down, because the category already titles the page.
 */
export const SETTINGS_IN_TAB: InjectionKey<boolean> = Symbol('settings-in-tab')
