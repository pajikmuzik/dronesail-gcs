import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'
import {
  mapAreaCancel,
  mapAreaDelete,
  mapAreaDismiss,
  mapAreaDownload,
  subscribeMaps,
  type MapAreaError,
  type MapBounds,
  type OfflineMaps,
} from '@/services/offlineMapsApi'
import { errorMessage } from '@/services/settingsApi'
import { mapErrorText } from '@/features/maparea/mapText'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/**
 * Offline map areas (ADR 0019). The core keeps the files and runs the
 * download, which goes on when the page is left; this store mirrors both.
 */
export const useOfflineMapsStore = defineStore('offlineMaps', () => {
  const t = i18n.global.t

  const maps = shallowRef<OfflineMaps>({ areas: [], revision: 0, download: { state: 'idle' } })
  const downloading = computed(() => maps.value.download.state === 'running')
  /** 0 to 100, or `null` while the total is not known. */
  const percent = computed(() => {
    const d = maps.value.download
    if (d.state !== 'running' || !d.total_bytes || d.done_bytes === null) return null
    return Math.min(100, (100 * d.done_bytes) / d.total_bytes)
  })
  /** The page shows how a download ends; elsewhere a toast does. */
  const pageOpen = ref(false)
  /** What the area screen's frame holds now. */
  const frame = shallowRef<MapBounds | null>(null)
  let subscribed = false

  function onMaps(next: OfflineMaps) {
    const before = maps.value.download
    maps.value = next
    const now = next.download
    if (before.state !== 'running' || now.state === 'running' || pageOpen.value) return
    if (now.state === 'done') {
      useToastStore().push({ tone: 'ok', title: t('offlineMaps.done', { name: now.name }) })
    } else if (now.state === 'failed') {
      failed(t('offlineMaps.failed', { name: now.name }), mapErrorText(now.error))
    }
  }

  function failed(title: string, description: string) {
    useToastStore().push({ tone: 'bad', title, description })
  }

  /** Runs an action; says so and answers `false` when it was refused or failed. */
  async function attempt(title: string, run: () => Promise<MapAreaError | null | void>): Promise<boolean> {
    try {
      const error = await run()
      if (error) failed(title, mapErrorText(error))
      return !error
    } catch (error) {
      failed(title, errorMessage(error))
      return false
    }
  }

  const download = (name: string, bounds: MapBounds) =>
    attempt(t('offlineMaps.notStarted'), () => mapAreaDownload(name, bounds))
  const cancel = () => attempt(t('offlineMaps.actionFailed'), mapAreaCancel)
  const dismiss = () => attempt(t('offlineMaps.actionFailed'), mapAreaDismiss)
  const remove = (id: string) => attempt(t('offlineMaps.notDeleted'), () => mapAreaDelete(id))

  /** Mirrors the core, from the start of the app. */
  async function follow() {
    if (subscribed) return
    subscribed = await attempt(t('offlineMaps.actionFailed'), () => subscribeMaps(onMaps))
  }

  return { maps, downloading, percent, pageOpen, frame, download, cancel, dismiss, remove, follow }
})
