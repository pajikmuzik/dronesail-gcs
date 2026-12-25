import { commands } from '@/bindings'
import { isTauri } from './tauri'

/** The same address as in `src-tauri/src/support.rs`, for a preview in a browser. */
const REPORT_URL = 'https://github.com/pajikmuzik/dronesail-gcs/issues/new/choose'

export async function openReportPage(): Promise<void> {
  if (isTauri()) await commands.openReportPage()
  else window.open(REPORT_URL, '_blank', 'noopener')
}

export async function openLogFolder(): Promise<void> {
  if (isTauri()) await commands.openLogFolder()
}
