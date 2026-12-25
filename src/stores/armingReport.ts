import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { RUN_PARAM, SKIP_PARAM } from '@/features/settings/setup/armingChecks'
import { useGcsStore } from './gcs'
import { useParamsStore } from './params'

/** The vehicle runs its checks once a second; an answer sooner than this may be to the old setting. */
const SETTLE_MS = 1500
/** The reasons can arrive this long before the result that says "failing". */
const REASONS_FIRST_MS = 3000

/**
 * From when on the vehicle's pre-arm answers count, per vehicle. A reason
 * from before the checks were changed says nothing about the checks of now.
 * Kept for the app's whole lifetime, since the setting can be changed on any page.
 */
export const useArmingReportStore = defineStore('armingReport', () => {
  const gcs = useGcsStore()
  const params = useParamsStore()
  const notBefore = ref(new Map<number, number>())

  const id = computed(() => gcs.activeVehicle?.system_id ?? null)
  const setting = computed(
    () => params.current?.params.find((p) => p.name === SKIP_PARAM || p.name === RUN_PARAM)?.value ?? null,
  )
  const later = (systemId: number, atUnixMs: number) =>
    notBefore.value.set(systemId, Math.max(atUnixMs, notBefore.value.get(systemId) ?? 0))

  watch(
    [
      id,
      setting,
      () => gcs.activeVehicle?.reboots,
      () => gcs.activeVehicle?.telemetry.health?.prearm,
    ] as const,
    ([now, value, reboots, prearm], [before, oldValue, oldReboots, oldPrearm]) => {
      if (now === null || now !== before) return
      if ((value !== oldValue && value !== null && oldValue !== null) || reboots !== oldReboots)
        later(now, Date.now() + SETTLE_MS)
      if (prearm === 'failing' && prearm !== oldPrearm) later(now, Date.now() - REASONS_FIRST_MS)
    },
  )

  const notBeforeUnixMs = computed(() => (id.value === null ? 0 : (notBefore.value.get(id.value) ?? 0)))
  /** "Passing" that the vehicle said about the checks as they were before; it is not ready until it says so again. */
  const passIsOld = computed(() => {
    const health = gcs.activeVehicle?.telemetry.health
    return health?.prearm === 'passing' && Date.now() - health.age_ms < notBeforeUnixMs.value
  })
  return { notBeforeUnixMs, passIsOld }
})
