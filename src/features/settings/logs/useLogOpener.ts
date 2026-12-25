import { onScopeDispose, ref } from 'vue'
import { useRouter } from 'vue-router'
import type { SavedLog } from '@/services/logsApi'
import { useLogViewStore } from '@/stores/logView'

/** Opens a log and goes to the log view; stays here when it can't be opened. */
export function useLogOpener(from: 'vehicle' | 'saved') {
  const view = useLogViewStore()
  const router = useRouter()
  /** The file being opened, for the button's spinner. */
  const openingFile = ref<string | null>(null)
  let left = false
  onScopeDispose(() => (left = true))

  async function show(request: Promise<boolean>) {
    if (!(await request)) return
    // A large log takes a moment; whoever has gone elsewhere is not called back.
    if (left) view.close()
    else await router.push({ name: 'log' })
  }

  async function open(file: SavedLog) {
    if (view.opening) return
    openingFile.value = file.file_name
    await show(view.openSaved(file, from))
    openingFile.value = null
  }

  const pick = () => show(view.openFile())

  return { openingFile, open, pick }
}
