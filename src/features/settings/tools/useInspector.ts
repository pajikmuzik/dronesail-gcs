import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import {
  clearInspector,
  inspectMessage,
  openInspector,
  type InspectedDetail,
  type InspectorSnapshot,
  type MessageKey,
} from '@/services/inspectorApi'
import { errorMessage } from '@/services/settingsApi'
import { useToastStore } from '@/ui'
import { useI18n } from 'vue-i18n'

const sameKey = (a: MessageKey, b: MessageKey) =>
  a.direction === b.direction &&
  a.link_id === b.link_id &&
  a.system_id === b.system_id &&
  a.component_id === b.component_id &&
  a.message_id === b.message_id

/**
 * The MAVLink traffic while the calling page is open. Pausing freezes what
 * is shown; the core goes on counting. A message picked while paused shows
 * its next values once, then stays frozen too.
 */
export function useInspector() {
  const snapshot = shallowRef<InspectorSnapshot>({ sources: [], detail: null })
  const detail = shallowRef<InspectedDetail | null>(null)
  const picked = ref<MessageKey | null>(null)
  const paused = ref(false)
  /** Why it could not start; a failed pick or clear only says so in a toast. */
  const error = ref<string | null>(null)
  const { t } = useI18n()
  const toasts = useToastStore()

  let close: (() => Promise<void>) | null = null
  let unmounted = false

  function onSnapshot(next: InspectorSnapshot) {
    const key = picked.value
    // An answer for the message picked before is not this one's.
    const mine = key && next.detail && sameKey(next.detail.key, key) ? next.detail : null
    if (!paused.value) {
      snapshot.value = next
      detail.value = mine
    } else if (mine && !detail.value) {
      detail.value = mine
    }
  }
  const failed = (cause: unknown) =>
    toasts.push({ tone: 'bad', title: t('tools.inspector.noAnswer'), description: errorMessage(cause) })

  onMounted(async () => {
    try {
      const stop = await openInspector(onSnapshot)
      // The page was left before the core answered.
      if (unmounted) await stop()
      else close = stop
    } catch (cause) {
      error.value = errorMessage(cause)
    }
  })
  onBeforeUnmount(() => {
    unmounted = true
    close?.().catch((cause: unknown) => console.error('close inspector', cause))
  })

  function pick(key: MessageKey | null) {
    if (key && picked.value && sameKey(key, picked.value)) return
    picked.value = key
    detail.value = null
    inspectMessage(key).catch(failed)
  }
  function clear() {
    clearInspector().catch(failed)
  }

  return {
    sources: computed(() => snapshot.value.sources),
    detail: computed(() => detail.value),
    picked: computed(() => picked.value),
    paused,
    error,
    pick,
    clear,
  }
}
