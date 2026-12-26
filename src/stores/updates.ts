import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'
import {
  openReleasePage,
  subscribeUpdates,
  updateCancel,
  updateCheck,
  updateDownload,
  updateInstall,
  updateRestart,
  type UpdateState,
} from '@/services/updatesApi'
import { errorMessage } from '@/services/settingsApi'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/**
 * Updates of the app (ADR 0035). The core looks for a new version, downloads,
 * checks and installs it, and knows what must not be cut off; this store
 * mirrors it.
 */
export const useUpdatesStore = defineStore('updates', () => {
  const state = shallowRef<UpdateState>({ status: { state: 'idle' }, blocker: null, way: 'page' })
  const status = computed(() => state.value.status)
  const blocker = computed(() => state.value.blocker)
  const way = computed(() => state.value.way)
  /** The new version, as long as the pilot can still decide about it. */
  const offered = computed(() => (status.value.state === 'available' ? status.value.version : null))
  /** 0 to 100, or `null` while the total is not known. */
  const percent = computed(() => {
    const s = status.value
    if (s.state !== 'downloading' || !s.total_bytes || s.done_bytes === null) return null
    return Math.min(100, (100 * s.done_bytes) / s.total_bytes)
  })
  /** The page shows everything itself; no notice is needed there. */
  const pageOpen = ref(false)

  let subscribed = false
  async function start() {
    if (subscribed) return
    subscribed = true
    await run(() => subscribeUpdates((next) => (state.value = next)))
  }

  async function run(step: () => Promise<void>) {
    try {
      await step()
    } catch (error) {
      useToastStore().push({
        tone: 'bad',
        title: i18n.global.t('updates.stepFailed'),
        description: errorMessage(error),
      })
    }
  }

  return {
    state,
    status,
    blocker,
    way,
    offered,
    percent,
    pageOpen,
    start,
    check: () => run(updateCheck),
    download: () => run(updateDownload),
    cancel: () => run(updateCancel),
    install: () => run(updateInstall),
    restart: () => run(updateRestart),
    openPage: () => run(openReleasePage),
  }
})
