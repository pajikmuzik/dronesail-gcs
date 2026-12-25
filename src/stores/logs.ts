import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'
import {
  savedLogs,
  vehicleLogDownload,
  vehicleLogs,
  vehicleLogsCancel,
  type ListedLog,
  type SavedLog,
} from '@/services/logsApi'
import { errorMessage } from '@/services/settingsApi'
import { logErrorText } from '@/features/logs/logText'
import { useGcsStore } from '@/stores/gcs'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

interface VehicleList {
  logs: ListedLog[] | null
  listing: boolean
  error: string | null
}
const NOTHING_READ: VehicleList = { logs: null, listing: false, error: null }

interface Job {
  systemId: number
  entry: ListedLog
}

/**
 * Logs on the vehicle and on this computer (ADR 0015). Downloads run one
 * after the other, because ArduPilot sends one log at a time, and go on when
 * the page is left.
 */
export const useLogsStore = defineStore('logs', () => {
  const gcs = useGcsStore()
  const t = i18n.global.t

  const vehicle = computed(() => gcs.activeVehicle)

  // ---- on the vehicle -------------------------------------------------------
  /** Per system id, so switching between vehicles never mixes their logs. */
  const lists = shallowRef<ReadonlyMap<number, VehicleList>>(new Map())
  const current = computed(() => lists.value.get(vehicle.value?.system_id ?? -1) ?? NOTHING_READ)

  /** The active vehicle's logs, newest first; `null` until read. */
  const vehicleList = computed(() => current.value.logs)
  const listing = computed(() => current.value.listing)
  const listError = computed(() => current.value.error)

  function updateList(systemId: number, patch: Partial<VehicleList>) {
    const next = new Map(lists.value)
    next.set(systemId, { ...(next.get(systemId) ?? NOTHING_READ), ...patch })
    lists.value = next
  }

  /** Reads the list again; the old one stays until the new one is there. */
  async function refreshVehicle() {
    const systemId = vehicle.value?.system_id
    // One request at a time: a download of this vehicle goes first.
    if (systemId === undefined || listing.value || queue.value.some((j) => j.systemId === systemId)) return
    updateList(systemId, { listing: true, error: null })
    try {
      const result = await vehicleLogs(systemId)
      if (result.outcome === 'done') updateList(systemId, { logs: result.logs })
      else updateList(systemId, { error: logErrorText(result.error) })
    } catch (error) {
      updateList(systemId, { error: errorMessage(error) })
    } finally {
      updateList(systemId, { listing: false })
    }
  }

  // ---- downloads ------------------------------------------------------------
  /** The running download first, then the waiting ones. */
  const queue = shallowRef<readonly Job[]>([])

  const jobOf = (logId: number) =>
    queue.value.findIndex((j) => j.systemId === vehicle.value?.system_id && j.entry.log.id === logId)

  function downloadState(logId: number): 'running' | 'waiting' | null {
    const index = jobOf(logId)
    return index < 0 ? null : index === 0 ? 'running' : 'waiting'
  }

  /** Runs one job; `false` when the ones behind it would fail as well. */
  async function run({ systemId, entry }: Job): Promise<boolean> {
    const toasts = useToastStore()
    const title = t('logs.toast.downloadFailed', { id: entry.log.id })
    try {
      const result = await vehicleLogDownload(systemId, entry.log)
      if (result.outcome === 'done') {
        toasts.push({
          tone: result.shorter ? 'warn' : 'ok',
          title: t('logs.toast.downloaded', { file: result.file_name }),
          description: result.shorter ? t('logs.toast.shorter') : undefined,
        })
        await refreshSaved()
        return true
      }
      if (result.error.kind === 'cancelled') return true
      toasts.push({ tone: 'bad', title, description: logErrorText(result.error) })
      return result.error.kind === 'empty' || result.error.kind === 'unreadable'
    } catch (error) {
      toasts.push({ tone: 'bad', title, description: errorMessage(error) })
      return false
    }
  }

  async function download(entry: ListedLog) {
    const systemId = vehicle.value?.system_id
    if (systemId === undefined || jobOf(entry.log.id) >= 0) return
    queue.value = [...queue.value, { systemId, entry }]
    if (queue.value.length > 1) return
    while (queue.value[0]) {
      const goOn = await run(queue.value[0])
      queue.value = goOn ? queue.value.slice(1) : []
    }
  }

  async function cancel(logId: number) {
    const index = jobOf(logId)
    if (index < 0) return
    if (index > 0) {
      queue.value = queue.value.filter((_, i) => i !== index)
      return
    }
    try {
      await vehicleLogsCancel(queue.value[0]!.systemId)
    } catch (error) {
      useToastStore().push({
        tone: 'bad',
        title: t('logs.toast.cancelFailed'),
        description: errorMessage(error),
      })
    }
  }

  // ---- on this computer -----------------------------------------------------
  const saved = shallowRef<SavedLog[] | null>(null)
  const savedError = ref<string | null>(null)

  async function refreshSaved() {
    try {
      saved.value = await savedLogs()
      savedError.value = null
    } catch (error) {
      savedError.value = errorMessage(error)
    }
  }

  /** The complete download of a vehicle's log, if it is here. A log that grew since is not. */
  function savedCopy(entry: ListedLog): SavedLog | null {
    return (
      saved.value?.find((s) => s.file_name === entry.file_name && s.size_bytes === entry.log.size_bytes) ??
      null
    )
  }

  return {
    vehicle,
    vehicleList,
    listing,
    listError,
    refreshVehicle,
    queue,
    downloadState,
    download,
    cancel,
    saved,
    savedError,
    refreshSaved,
    savedCopy,
  }
})
