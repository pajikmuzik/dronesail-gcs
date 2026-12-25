import { ref, watch } from 'vue'
import { useGcsStore } from '@/stores/gcs'

/**
 * Open state of a dialog that asks about the active vehicle. It closes when
 * another vehicle becomes active, so a confirm never reaches a vehicle the
 * pilot was not asked about.
 */
export function useVehicleDialog() {
  const gcs = useGcsStore()
  const open = ref(false)
  watch(
    () => gcs.activeVehicle?.system_id,
    () => (open.value = false),
  )
  return open
}
