import { defineStore } from 'pinia'
import { computed, ref, shallowRef, watch } from 'vue'
import {
  paramsDownload,
  paramsExport,
  paramsGet,
  paramsImport,
  paramsSet,
  type InvalidValue,
  type Param,
  type ParamError,
  type ParamFile,
  type ParamList,
} from '@/services/paramsApi'
import { errorMessage } from '@/services/settingsApi'
import { useGcsStore } from '@/stores/gcs'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useSettingsStore } from '@/stores/settings'
import { formatParamValue } from '@/features/settings/parameters/paramView'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/**
 * Sensor types and OSD switches that turn a whole group of parameters on
 * (`AP_PARAM_FLAG_ENABLE`): at 0 the vehicle leaves the group out of its list.
 */
const GROUP_SWITCH = /^(FLOW_TYPE|VISO_TYPE|RNGFND[1-9A]_TYPE|GPS[12]?_TYPE2?|OSD_TYPE|OSD[1-6]_ENABLE)$/

/**
 * The active vehicle's parameters, mirrored from the core. The core keeps
 * the list and its revision; this store fetches it again whenever the
 * revision in the vehicle snapshot moves on, and turns results into toasts.
 */
export const useParamsStore = defineStore('params', () => {
  const gcs = useGcsStore()
  const list = shallowRef<ParamList | null>(null)
  /** Vehicles with a download this store asked for running; one vehicle's does not block another's. */
  const downloadingFor = shallowRef<ReadonlySet<number>>(new Set())
  /** A download this store asked for is running for the active vehicle. */
  const downloading = computed(
    () => vehicle.value !== null && downloadingFor.value.has(vehicle.value.system_id),
  )

  function setDownloading(systemId: number, on: boolean) {
    const next = new Set(downloadingFor.value)
    if (on) next.add(systemId)
    else next.delete(systemId)
    downloadingFor.value = next
  }
  /** The last download failed; cleared by the next one. */
  const lastError = ref<ParamError | null>(null)

  const vehicle = computed(() => gcs.activeVehicle)
  /** Progress of the download running with the vehicle (whoever started it). */
  const transfer = computed(() => vehicle.value?.param_transfer ?? null)
  const busy = computed(() => downloading.value || transfer.value !== null)
  /** The list belongs to the active vehicle. */
  const current = computed(() =>
    list.value && list.value.system_id === vehicle.value?.system_id ? list.value : null,
  )

  const t = i18n.global.t

  function formatDuration(ms: number): string {
    return ms < 1000 ? t('params.duration.ms', { ms }) : t('params.duration.s', { s: (ms / 1000).toFixed(1) })
  }

  function invalidText(reason: InvalidValue): string {
    return reason.kind === 'out_of_type_range'
      ? t('params.edit.problem.type_range', { min: reason.min ?? '—', max: reason.max ?? '—' })
      : t(`params.edit.problem.${reason.kind}`)
  }

  function errorText(error: ParamError): string {
    switch (error.kind) {
      case 'timed_out':
        return error.total === null
          ? t('params.error.timed_out_unknown')
          : t('params.error.timed_out', { received: error.received, total: error.total })
      case 'invalid_value':
        return invalidText(error.reason)
      case 'rejected':
        return t('params.error.rejected', { value: error.value ?? '—' })
      default:
        return t(`params.error.${error.kind}`)
    }
  }

  /**
   * Keeps a list only if it is for the active vehicle and not older than the
   * one held: a slow fetch must not overwrite a newer list (the core bumps
   * `revision` on every change).
   */
  function accept(next: ParamList): boolean {
    if (next.system_id !== vehicle.value?.system_id) return false
    const held = list.value
    if (held && held.system_id === next.system_id && held.revision > next.revision) return false
    list.value = next
    return true
  }

  /**
   * The last fetch of a changed list failed: the table still shows the list
   * read before, which may be out of date. The next revision change asks again.
   */
  const refreshFailed = ref(false)

  async function refresh(systemId: number) {
    try {
      const result = await paramsGet(systemId)
      if (systemId !== vehicle.value?.system_id) return
      if (result.outcome === 'done') {
        accept(result.list)
        refreshFailed.value = false
      } else {
        refreshFailed.value = true
      }
    } catch {
      if (systemId === vehicle.value?.system_id) refreshFailed.value = true
    }
  }

  // Values changed on the vehicle (or another window downloaded): fetch again.
  // One getter per value: a getter that returns an array returns a new one each
  // time, so the watcher would run on every telemetry update.
  watch(
    [() => vehicle.value?.system_id, () => vehicle.value?.param_revision],
    ([systemId, revision], [previousId, previousRevision]) => {
      if (systemId === undefined || revision === undefined) return
      // The core holds none: the vehicle's last link was closed and it is back.
      // What was read before that may not be true any more, so it isn't shown.
      if (revision === null) {
        if (list.value?.system_id === systemId) list.value = null
        // Back so fast that no snapshot was without it: the pages must hear of it.
        if (systemId === previousId && typeof previousRevision === 'number') markOutdated(systemId)
        return
      }
      if (list.value?.system_id === systemId && list.value.revision === revision) return
      void refresh(systemId)
    },
    { immediate: true },
  )

  /** Downloads every parameter of the active vehicle. */
  async function download(): Promise<boolean> {
    const v = vehicle.value
    if (!v || downloadingFor.value.has(v.system_id)) return false
    const toasts = useToastStore()
    setDownloading(v.system_id, true)
    lastError.value = null
    const mark = marks.value[v.system_id]
    // Read while the vehicle starts (the pilot asked), the list may hold
    // values it corrects a moment later: it stays out of date.
    const early = v.starting
    try {
      const result = await paramsDownload(v.system_id)
      if (result.outcome === 'failed') {
        // The error belongs to that vehicle; after a switch it must not block the next one's download.
        // Cut off by a reboot, it is not final either: the list is read again after it.
        if (!early && v.system_id === vehicle.value?.system_id && marks.value[v.system_id] === mark)
          lastError.value = result.error
        toasts.push({
          tone: 'bad',
          title: t('params.toast.downloadFailed'),
          description: errorText(result.error),
        })
        return false
      }
      if (!early && marks.value[v.system_id] === mark) unmark(v.system_id)
      // The pilot switched vehicle while it ran: the list is not shown, so say nothing.
      if (!accept(result.list)) return false
      refreshFailed.value = false
      toasts.push({
        tone: 'ok',
        title: t('params.toast.downloaded', { count: result.list.params.length }),
        description: t(`params.source.${result.list.source}`, {
          duration: formatDuration(result.list.duration_ms),
        }),
      })
      return true
    } catch (error) {
      toasts.push({ tone: 'bad', title: t('params.toast.downloadFailed'), description: errorMessage(error) })
      return false
    } finally {
      setDownloading(v.system_id, false)
    }
  }

  /**
   * The list held is from before a restart or a change of the vehicle. Unlike
   * `outdated`, this also holds while the vehicle starts and the new list is
   * read: until then nothing in the old one is known to be true.
   */
  const listFromBefore = computed(
    () => vehicle.value !== null && marks.value[vehicle.value.system_id] !== undefined,
  )
  /**
   * The vehicle may have other parameters than the list held: it rebooted
   * (a driver's own parameters exist only once it runs), it was read while
   * it started, or a sensor was turned on or off (ArduPilot hides the
   * parameters of one that is off). Not said while it starts (a
   * new list could be wrong too) or is not heard: pages read again when
   * this turns true.
   */
  const outdated = computed(
    () =>
      vehicle.value !== null &&
      !vehicle.value.starting &&
      !vehicle.value.stale &&
      !busy.value &&
      marks.value[vehicle.value.system_id] !== undefined,
  )
  /** By vehicle, how often its list went out of date since it was read: a second time during a download asks for another one. */
  const marks = ref<Record<number, number>>({})
  function markOutdated(systemId: number) {
    marks.value = { ...marks.value, [systemId]: (marks.value[systemId] ?? 0) + 1 }
  }
  function unmark(systemId: number) {
    marks.value = Object.fromEntries(Object.entries(marks.value).filter(([id]) => Number(id) !== systemId))
  }
  /** By vehicle, the reboots seen and whether it was starting. */
  const bootsSeen = new Map<number, { reboots: number; starting: boolean }>()
  watch(
    () => gcs.snapshot.vehicles.map((v) => `${v.system_id}:${v.reboots}:${v.starting}`).join(),
    () => {
      const vehicles = gcs.snapshot.vehicles
      for (const id of [...bootsSeen.keys()].filter((id) => !vehicles.some((v) => v.system_id === id))) {
        bootsSeen.delete(id)
        unmark(id)
      }
      for (const { system_id, reboots, starting } of vehicles) {
        const seen = bootsSeen.get(system_id)
        bootsSeen.set(system_id, { reboots, starting })
        const rebooted = seen !== undefined && seen.reboots !== reboots
        // Also a vehicle connected just after it got power: its first list may already be on its way.
        const started = starting && !seen?.starting
        // Also a restart by pulling the battery puts written settings into effect.
        if (rebooted) clearRebootNeeded(system_id)
        if (!rebooted && !started) continue
        markOutdated(system_id)
        // What failed before the reboot may work after it.
        if (system_id === vehicle.value?.system_id) lastError.value = null
      }
    },
    { immediate: true },
  )

  /** Downloads once when a vehicle is there and nothing was downloaded yet, or the list is out of date. */
  function ensureLoaded() {
    const v = vehicle.value
    if (!v || v.stale || v.starting || busy.value || lastError.value !== null) return
    // An outdated list waits for the landing: the link is needed in flight.
    // With no list at all (first connection, or back after a disconnect) it is
    // read even then, or the pages would have nothing to show.
    if (v.param_revision === null || (outdated.value && !v.armed)) void download()
  }

  // ---- writes (ADR 0007) ----------------------------------------------------

  /** The parameter being written now, if any. */
  const writing = ref<string | null>(null)
  /**
   * On while a reviewed batch (RC calibration, motor mapping, starting
   * values) is open: parameter fields stay read-only, so nothing writes
   * between its writes or changes what it reviewed. Each holder has its own
   * key, so one that ends late cannot release another's.
   */
  const lockHolders = shallowRef<ReadonlySet<symbol>>(new Set())
  const writeLock = computed(() => lockHolders.value.size > 0)
  /** A longer task writes by itself and may reboot: no batch of values starts beside it. */
  const taskRunning = ref(false)
  function setWriteLock(holder: symbol, on: boolean) {
    if (lockHolders.value.has(holder) === on) return
    const next = new Set(lockHolders.value)
    if (on) next.add(holder)
    else next.delete(holder)
    lockHolders.value = next
  }
  /** Written parameters that need a reboot to take effect, by vehicle. */
  const rebootNeeded = ref<Record<number, string[]>>({})
  const pendingReboot = computed(() =>
    vehicle.value ? (rebootNeeded.value[vehicle.value.system_id] ?? []) : [],
  )

  /**
   * Values typed into the table but not written yet, by name. Kept here, not
   * in the rows: the table only renders rows near the viewport.
   */
  const drafts = shallowRef<ReadonlyMap<string, string>>(new Map())

  /**
   * Drafts whose last write failed. They are not written again by
   * themselves (each blur would retry and toast); the row waits for Write
   * until the pilot changes the text.
   */
  const failed = shallowRef<ReadonlySet<string>>(new Set())

  function setFailed(name: string, on: boolean) {
    if (failed.value.has(name) === on) return
    const next = new Set(failed.value)
    if (on) next.add(name)
    else next.delete(name)
    failed.value = next
  }

  function setDraft(name: string, text: string | null) {
    const next = new Map(drafts.value)
    if (text === null) next.delete(name)
    else next.set(name, text)
    drafts.value = next
    setFailed(name, false)
  }

  // Drafts belong to one vehicle.
  watch(
    () => vehicle.value?.system_id,
    () => {
      if (drafts.value.size > 0) drafts.value = new Map()
      if (failed.value.size > 0) failed.value = new Set()
      refreshFailed.value = false
      lastError.value = null
    },
  )

  /** Shows the verified value at once; the next fetch brings the same. */
  function patch(param: Param) {
    const held = list.value
    if (!held || held.system_id !== vehicle.value?.system_id) return
    list.value = { ...held, params: held.params.map((p) => (p.name === param.name ? param : p)) }
  }

  /**
   * Writes one parameter the pilot confirmed and reports the verified result.
   * Returns the error, if any, so the row can show it next to the change.
   */
  async function write(
    name: string,
    value: number,
    options: {
      /** No success toast: a batch (RC calibration) reports once. Failures still toast. */
      quiet?: boolean
      /** Refuse unless this is still the active vehicle (a batch never moves on to another one). */
      systemId?: number
      /** The pilot held the button. Without it the core writes only to a disarmed vehicle (ADR 0028). */
      held?: boolean
    } = {},
  ): Promise<ParamError | null> {
    const v = vehicle.value
    if (!v || (options.systemId !== undefined && v.system_id !== options.systemId))
      return { kind: 'no_vehicle' }
    // One write at a time (ADR 0007), whatever the UI managed to send: a
    // second call while one runs is refused here, not left to render timing.
    if (writing.value !== null) return { kind: 'busy' }
    const toasts = useToastStore()
    // Read now: the pilot may switch vehicle before the vehicle answers, and
    // the reboot hint must come from the metadata of the vehicle written to.
    const meta = useParamMetaStore().of(name)
    /** Drafts and failures belong to the active vehicle; a late answer for another leaves them. */
    const stillActive = () => vehicle.value?.system_id === v.system_id
    writing.value = name
    try {
      const result = await paramsSet(v.system_id, name, value, options.held ?? false)
      if (result.outcome === 'failed') {
        if (stillActive()) setFailed(name, true)
        toasts.push({
          tone: 'bad',
          title: t('params.toast.writeFailed', { name }),
          description: errorText(result.error),
        })
        return result.error
      }
      const p = result.param
      const before = current.value?.params.find((held) => held.name === name)?.value ?? null
      patch(p)
      if (stillActive() && GROUP_SWITCH.test(name) && (before === 0) !== (p.value === 0))
        markOutdated(v.system_id)
      if (stillActive()) setDraft(name, null)
      if (!options.quiet)
        toasts.push({
          tone: 'ok',
          title: t('params.toast.written', {
            name,
            value: formatParamValue(p.value, p.param_type !== 'float'),
          }),
          description: meta?.reboot_required ? t('params.reboot.toast') : undefined,
        })
      if (meta?.reboot_required) {
        const held = rebootNeeded.value[v.system_id] ?? []
        if (!held.includes(name))
          rebootNeeded.value = { ...rebootNeeded.value, [v.system_id]: [...held, name] }
      }
      return null
    } catch (error) {
      toasts.push({
        tone: 'bad',
        title: t('params.toast.writeFailed', { name }),
        description: errorMessage(error),
      })
      if (stillActive()) setFailed(name, true)
      // The generated ParamError has no transport variant; the toast carries the real message.
      return { kind: 'cancelled' }
    } finally {
      writing.value = null
    }
  }

  /** Forgets the reboot hint (after a reboot, or when the pilot dismisses it). */
  function clearRebootNeeded(systemId = vehicle.value?.system_id) {
    if (systemId === undefined) return
    const next = { ...rebootNeeded.value }
    delete next[systemId]
    rebootNeeded.value = next
  }

  // ---- favourites -------------------------------------------------------------

  const settings = useSettingsStore()
  const favourites = computed<ReadonlySet<string>>(() => new Set(settings.settings.favourite_params ?? []))

  /**
   * Star saves run one after another: each reads the list as the previous
   * save left it, so a failed save rolls back only its own toggle.
   */
  let favouriteSaves: Promise<unknown> = Promise.resolve()

  function toggleFavourite(name: string): Promise<unknown> {
    const save = favouriteSaves.then(() => {
      const names = settings.settings.favourite_params ?? []
      return settings.update({
        favourite_params: names.includes(name) ? names.filter((n) => n !== name) : [...names, name].sort(),
      })
    })
    // `update` reports its own failures; if it ever throws, the next toggle must still run.
    favouriteSaves = save.catch(() => undefined)
    return save
  }

  // ---- comparing with a .param file -----------------------------------------

  const compared = shallowRef<ParamFile | null>(null)
  const fileValues = computed<ReadonlyMap<string, number>>(
    () =>
      new Map(
        (compared.value?.entries ?? []).flatMap((e) =>
          e.value === null ? [] : [[e.name, e.value] as const],
        ),
      ),
  )
  /** Names in the file that the vehicle does not have; none until the vehicle's list is there. */
  const fileOnly = computed(() => {
    if (!current.value) return []
    const names = new Set(current.value.params.map((p) => p.name))
    return (compared.value?.entries ?? []).filter((e) => !names.has(e.name)).map((e) => e.name)
  })

  /** Opens a `.param` file to compare with the vehicle; writes nothing. */
  async function openFile(): Promise<boolean> {
    const toasts = useToastStore()
    try {
      const result = await paramsImport(t('params.compare.openTitle'))
      if (result.outcome === 'cancelled') return false
      if (result.outcome === 'failed') {
        toasts.push({ tone: 'bad', title: t('params.compare.openFailed'), description: result.error })
        return false
      }
      if (result.file.entries.length === 0) {
        toasts.push({
          tone: 'bad',
          title: t('params.compare.openFailed'),
          description: t('params.compare.noEntries'),
        })
        return false
      }
      compared.value = result.file
      if (result.file.skipped_lines.length > 0) {
        toasts.push({
          tone: 'warn',
          title: t('params.compare.skipped', { count: result.file.skipped_lines.length }),
          description: t('params.compare.skippedLines', {
            lines: result.file.skipped_lines.slice(0, 10).join(', '),
          }),
        })
      }
      return true
    } catch (error) {
      toasts.push({ tone: 'bad', title: t('params.compare.openFailed'), description: errorMessage(error) })
      return false
    }
  }

  function closeFile() {
    compared.value = null
  }

  /** Saves the list as a `.param` file through a save dialog. */
  async function exportFile(): Promise<void> {
    const v = vehicle.value
    if (!v || !current.value) return
    const toasts = useToastStore()
    try {
      const result = await paramsExport({
        system_id: v.system_id,
        title: t('params.exportTitle'),
        file_stem: t('params.exportStem', { sysid: v.system_id }),
      })
      if (result.outcome === 'saved') {
        toasts.push({
          tone: 'ok',
          title: t('params.toast.exported', { file: result.file_name, count: result.count }),
        })
      } else if (result.outcome === 'failed') {
        toasts.push({
          tone: 'bad',
          title: t('params.toast.exportFailed'),
          description: errorText(result.error),
        })
      }
    } catch (error) {
      toasts.push({ tone: 'bad', title: t('params.toast.exportFailed'), description: errorMessage(error) })
    }
  }

  return {
    list,
    current,
    vehicle,
    transfer,
    busy,
    downloading,
    lastError,
    refreshFailed,
    writeLock,
    setWriteLock,
    taskRunning,
    download,
    ensureLoaded,
    outdated,
    listFromBefore,
    exportFile,
    errorText,
    formatDuration,
    writing,
    write,
    drafts,
    setDraft,
    failed,
    pendingReboot,
    clearRebootNeeded,
    favourites,
    toggleFavourite,
    compared,
    fileValues,
    fileOnly,
    openFile,
    closeFile,
  }
})
