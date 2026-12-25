import { commands } from '@/bindings'
import { isTauri } from './tauri'

/** Writes the start times to the app's log file. Nobody waits for it. */
export async function reportStart(pageMs: number, shownMs: number, mapMs: number | null) {
  if (!isTauri()) return
  await commands.reportStart(pageMs, shownMs, mapMs).catch(() => {})
}
