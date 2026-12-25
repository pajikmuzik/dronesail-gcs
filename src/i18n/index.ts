import { createI18n } from 'vue-i18n'
import en from './en.json'

export type MessageSchema = typeof en

/**
 * All UI strings go through vue-i18n (lint rule `no-raw-text`). English is the
 * only locale at release; adding one means adding a JSON file here.
 */
export const i18n = createI18n<[MessageSchema], 'en'>({
  legacy: false,
  locale: 'en',
  fallbackLocale: 'en',
  messages: { en },
})
