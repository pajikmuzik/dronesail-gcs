import { onScopeDispose, watch } from 'vue'
import type { StreamGroup } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'

/**
 * Keeps the active vehicle's messages of one group (sensors, servo outputs)
 * coming while the calling page is open. The core asks the vehicle for them
 * and puts them back to the vehicle's own rate once no page needs them, so
 * they cost no link bandwidth in flight.
 */
export function usePageStreams(group: StreamGroup) {
  const gcs = useGcsStore()
  let release: (() => void) | null = null
  watch(
    () => gcs.activeVehicle?.system_id ?? null,
    (systemId) => {
      release?.()
      release = systemId === null ? null : gcs.holdPageStreams(systemId, group)
    },
    { immediate: true },
  )
  onScopeDispose(() => release?.())
}
