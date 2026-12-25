import { computed, onMounted, watch } from 'vue'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import { staleAfter } from '@/features/live/tileStatus'

/**
 * What the read-only Setup pages need about the active vehicle: its
 * telemetry, whether a topic is stale (same rule as the Live tiles), and,
 * with `withParams`, its parameter values by name (downloaded on first use,
 * like the Parameters page does).
 */
export function useSetupVehicle(options: { withParams?: boolean } = {}) {
  const gcs = useGcsStore()
  const params = useParamsStore()

  const vehicle = computed(() => gcs.activeVehicle)
  const telemetry = computed(() => vehicle.value?.telemetry ?? null)
  const lowBandwidth = computed(() => {
    const link = gcs.links.find((l) => vehicle.value?.links.includes(l.id))
    return link?.stream_profile === 'low_bandwidth'
  })

  /** A topic is stale when the vehicle is lost or the topic is late for its requested period. */
  function isStale(ageMs: number | null | undefined, periodMs: number): boolean {
    if (vehicle.value?.stale) return true
    return ageMs !== null && ageMs !== undefined && ageMs > staleAfter(periodMs, lowBandwidth.value)
  }

  const values = computed(() => {
    const map = new Map<string, number | null>()
    for (const p of params.current?.params ?? []) map.set(p.name, p.value)
    return map
  })
  /** A parameter's value; `null` when unknown or the list is not loaded. */
  const param = (name: string): number | null => values.value.get(name) ?? null
  const paramsLoaded = computed(() => params.current !== null)

  if (options.withParams) {
    onMounted(() => params.ensureLoaded())
    watch([() => vehicle.value?.system_id, () => params.outdated], () => params.ensureLoaded())
  }

  return { vehicle, telemetry, lowBandwidth, isStale, param, paramsLoaded, params }
}
