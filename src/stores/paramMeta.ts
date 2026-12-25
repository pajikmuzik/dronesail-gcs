import { oldParamMeta } from '@/features/settings/shared/oldParamMeta'
import { defineStore } from 'pinia'
import { computed, ref, shallowRef, watch } from 'vue'
import {
  paramMetaDownload,
  paramMetaGet,
  type MetaError,
  type ParamMeta,
  type ParamMetaResult,
} from '@/services/paramsApi'
import { errorMessage } from '@/services/settingsApi'
import { useGcsStore } from '@/stores/gcs'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

type Loaded = Extract<ParamMetaResult, { outcome: 'done' }>

/**
 * Needs a reboot although ArduPilot's metadata doesn't say so: rangefinders
 * are only looked for at boot (`RangeFinder::init`).
 */
const REBOOT_TOO = /^RNGFND[1-9A]_TYPE$/

/**
 * Descriptions, units, ranges and options for the active vehicle's
 * parameters (ADR 0007). Loads the best set the app has whenever the
 * vehicle, its class or its firmware changes; downloads only when the pilot
 * asks.
 */
export const useParamMetaStore = defineStore('paramMeta', () => {
  const gcs = useGcsStore()
  const t = i18n.global.t
  const loaded = shallowRef<(Loaded & { systemId: number }) | null>(null)
  const byName = shallowRef<ReadonlyMap<string, ParamMeta>>(new Map())
  const error = ref<MetaError | null>(null)
  const downloading = ref(false)

  const vehicle = computed(() => gcs.activeVehicle)
  /** What the loaded set describes, for the active vehicle only. */
  const info = computed(() => {
    const l = loaded.value
    if (!l || l.systemId !== vehicle.value?.system_id) return null
    return {
      vehicle: l.meta.vehicle,
      version: l.meta.version,
      source: l.meta.source,
      matchesFirmware: l.matches_firmware,
      availableVersion: l.available_version,
    }
  })
  /** A download would give a better match than what is loaded. */
  const canDownload = computed(
    () => info.value !== null && !info.value.matchesFirmware && info.value.availableVersion !== null,
  )

  function apply(systemId: number, result: ParamMetaResult) {
    if (result.outcome === 'failed') {
      error.value = result.error
      return
    }
    error.value = null
    loaded.value = { ...result, systemId }
    byName.value = new Map(
      result.meta.params.map((m) => [m.name, REBOOT_TOO.test(m.name) ? { ...m, reboot_required: true } : m]),
    )
  }

  let lastLoad = 0

  async function load(systemId: number) {
    const mine = ++lastLoad
    try {
      const result = await paramMetaGet(systemId)
      // A later load knows more, such as the firmware version.
      if (mine === lastLoad && vehicle.value?.system_id === systemId) apply(systemId, result)
    } catch {
      // Metadata is optional: parameters still show without it.
    }
  }

  // One getter per value: a getter that returns an array returns a new one each
  // time, so the watcher would run on every telemetry update.
  watch(
    [() => vehicle.value?.system_id, () => vehicle.value?.class, () => vehicle.value?.firmware_version],
    ([systemId]) => {
      if (systemId !== undefined) void load(systemId)
    },
    { immediate: true },
  )

  function errorText(e: MetaError): string {
    return e.kind === 'not_published'
      ? t('params.meta.error.not_published', { version: e.version })
      : e.kind === 'network' || e.kind === 'invalid'
        ? t(`params.meta.error.${e.kind}`, { message: e.message })
        : t(`params.meta.error.${e.kind}`)
  }

  /** Downloads the set for the vehicle's firmware version. */
  async function download(): Promise<boolean> {
    const v = vehicle.value
    if (!v || downloading.value) return false
    const toasts = useToastStore()
    downloading.value = true
    try {
      const result = await paramMetaDownload(v.system_id)
      if (result.outcome === 'failed') {
        toasts.push({
          tone: 'bad',
          title: t('params.meta.downloadFailed'),
          description: errorText(result.error),
        })
        return false
      }
      // The set belongs to that vehicle; another one may be active by now.
      if (vehicle.value?.system_id === v.system_id) {
        lastLoad++
        apply(v.system_id, result)
      }
      toasts.push({
        tone: 'ok',
        title: t('params.meta.downloaded', { version: versionText(result.meta.version) }),
      })
      return true
    } catch (e) {
      toasts.push({ tone: 'bad', title: t('params.meta.downloadFailed'), description: errorMessage(e) })
      return false
    } finally {
      downloading.value = false
    }
  }

  function versionText(version: string): string {
    return version === 'dev' ? t('params.meta.dev') : version
  }

  /** Metadata of one parameter, if the set documents it. */
  function of(name: string): ParamMeta | undefined {
    if (!info.value) return undefined
    const find = (n: string) => byName.value.get(n)
    return find(name) ?? oldParamMeta(name, find)
  }

  const all = computed<ReadonlyMap<string, ParamMeta>>(() => (info.value ? byName.value : new Map()))

  return { info, all, error, canDownload, downloading, download, of, versionText }
})
