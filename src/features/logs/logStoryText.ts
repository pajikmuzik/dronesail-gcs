import { i18n } from '@/i18n'
import type { LogStoryEntry } from './logData'
import { eventText, eventTone, type EventTone } from './logText'

const { t } = i18n.global

export const TONE_DOT: Record<EventTone, string> = {
  bad: 'bg-bad',
  warn: 'bg-warn',
  neutral: 'bg-fg-subtle',
}

/** The mode's name, or its number when the log's firmware has a mode this app doesn't know. */
export const modeText = (mode: { name: string | null; number: number }) =>
  mode.name ?? t('logs.events.unknownMode', { number: mode.number })

export function storyText(entry: LogStoryEntry): string {
  if (entry.kind === 'log') return eventText(entry.what)
  if (entry.kind === 'armed') return entry.armed ? t('logs.events.armed') : t('logs.events.disarmed')
  return entry.name === null ? modeText(entry) : t('logs.events.mode', { mode: entry.name })
}

export const storyTone = (entry: LogStoryEntry): EventTone =>
  entry.kind === 'log' ? eventTone(entry.what) : 'neutral'
