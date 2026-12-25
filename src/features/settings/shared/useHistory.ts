import { shallowRef, watch, type ShallowRef } from 'vue'
import { useGcsStore } from '@/stores/gcs'

/**
 * Rolling samples of a live value, oldest first, one per core snapshot
 * (4 Hz). `sample` returns the value now: `null` leaves a gap (the value is
 * unknown), `undefined` adds nothing (the topic is stale or missing, so the
 * chart freezes instead of drawing old data again). `key` names what is
 * sampled (vehicle, sensor index); when it changes the history restarts.
 */
export function useHistory<T>(
  sample: () => T | null | undefined,
  capacity: number,
  key: () => unknown = () => null,
): ShallowRef<readonly (T | null)[]> {
  const gcs = useGcsStore()
  const samples = shallowRef<readonly (T | null)[]>([])
  watch(key, () => (samples.value = []))
  watch(
    () => gcs.snapshot,
    () => {
      const next = sample()
      if (next === undefined) return
      const kept = samples.value.length >= capacity ? samples.value.slice(1 - capacity) : samples.value
      samples.value = [...kept, next]
    },
  )
  return samples
}
