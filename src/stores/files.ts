import { defineStore } from 'pinia'
import { computed, shallowRef } from 'vue'
import {
  localFilesPick,
  localFolderMake,
  localFolderPick,
  vehicleFileDownload,
  vehicleFiles,
  vehicleFilesCancel,
  vehicleFilesChange,
  vehicleFilesSearch,
  vehicleFileUpload,
  type FileChange,
  type FileError,
  type LocalPick,
  type VehicleFile,
} from '@/services/filesApi'
import { errorMessage } from '@/services/settingsApi'
import {
  CARD,
  fileErrorText,
  inScripts,
  isScript,
  joinPath,
  namesBelow,
  placesFor,
} from '@/features/settings/files/filePaths'
import { useFlightStore } from '@/stores/flight'
import { useGcsStore } from '@/stores/gcs'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

interface Folder {
  path: string
  /** `null` until read. */
  files: VehicleFile[] | null
  reading: boolean
  /** Why it could not be read. */
  problem: { missing: boolean; text: string } | null
  /** Names at the top of the card, once read: they tell where scripts and logs are. */
  cardFolders: string[] | null
}
const NOTHING_READ: Folder = { path: CARD, files: null, reading: false, problem: null, cardFolders: null }

/** What runs now. One at a time, as the vehicle's core allows. */
export interface FileJob {
  kind: 'search' | 'download' | 'upload' | 'change'
  systemId: number
  /** The file it works on, and how many are done of how many. */
  name: string
  index: number
  count: number
  /** Bytes of the files before this one, and of all; `null` when a size is unknown. */
  bytesBefore: number
  bytesTotal: number | null
  stopping: boolean
}

/** Files the pilot picked to upload, checked against the folder shown. */
export interface UploadPlan {
  systemId: number
  folder: string
  picks: LocalPick[]
  /** Picked names that replace something. The pilot is asked first. */
  taken: string[]
  /** The files that would be gone: of a taken name, or left by an upload that broke off. */
  replaced: string[]
}

/** What a delete would remove. */
export interface RemovalPlan {
  systemId: number
  picked: VehicleFile[]
  /** Everything inside the picked folders. */
  inside: VehicleFile[]
}

/** These concern one file; the others can still be transferred. */
const ONE_FILE: ReadonlySet<FileError['kind']> = new Set([
  'not_found',
  'exists',
  'read_only',
  'bad_name',
  'path_too_long',
  'too_large',
  'refused',
  'damaged',
  'not_in_place',
])

/**
 * Files on the vehicle (ADR 0016): the folder shown, and downloads, uploads
 * and changes. They go on when the page is left. While armed only folders
 * may be read; the core stops anything else.
 */
export const useFilesStore = defineStore('files', () => {
  const gcs = useGcsStore()
  const t = i18n.global.t
  const vehicle = computed(() => gcs.activeVehicle)

  // ---- the folder shown -------------------------------------------------------
  /** Per system id, so switching between vehicles never mixes their files. */
  const folders = shallowRef<ReadonlyMap<number, Folder>>(new Map())
  const folder = computed(() => folders.value.get(vehicle.value?.system_id ?? -1) ?? NOTHING_READ)
  const places = computed(() => placesFor(folder.value.cardFolders))

  function update(systemId: number, patch: Partial<Folder>) {
    const next = new Map(folders.value)
    next.set(systemId, { ...(next.get(systemId) ?? NOTHING_READ), ...patch })
    folders.value = next
  }

  /** The last folder asked for, and the request running, by vehicle. */
  const turns = new Map<number, number>()
  const running = new Map<number, Promise<unknown>>()

  async function read(systemId: number, path: string) {
    const turn = (turns.get(systemId) ?? 0) + 1
    turns.set(systemId, turn)
    const same = folders.value.get(systemId)?.path === path
    // The list of the same folder stays until the new one is there.
    update(systemId, { path, reading: true, problem: null, ...(same ? {} : { files: null }) })
    // The vehicle reads one folder at a time; the one no longer wanted is given up.
    const before = running.get(systemId)
    if (before) {
      await vehicleFilesCancel(systemId).catch(() => undefined)
      await before.catch(() => undefined)
    }
    if (turns.get(systemId) !== turn) return
    const request = vehicleFiles(systemId, path)
    running.set(systemId, request)
    let patch: Partial<Folder>
    try {
      const result = await request
      if (result.outcome === 'done') {
        patch = { files: shown(path, result.files) }
        if (path === CARD) patch.cardFolders = result.files.filter((f) => f.is_dir).map((f) => f.name)
      } else {
        patch = {
          files: null,
          problem: { missing: result.error.kind === 'not_found', text: fileErrorText(result.error) },
        }
      }
    } catch (error) {
      patch = { files: null, problem: { missing: false, text: errorMessage(error) } }
    } finally {
      if (running.get(systemId) === request) running.delete(systemId)
    }
    if (turns.get(systemId) === turn) update(systemId, { ...patch, reading: false })
  }

  /** Reads a folder of the active vehicle and shows it. */
  async function open(path: string) {
    const systemId = vehicle.value?.system_id
    if (systemId !== undefined && !occupied.value) await read(systemId, path)
  }
  const refresh = () => open(folder.value.path)

  // ---- jobs -------------------------------------------------------------------
  const job = shallowRef<FileJob | null>(null)
  /** A file dialog of the computer is open. */
  const picking = shallowRef(false)
  const busy = computed(() => job.value !== null || picking.value)
  /** Folders of the active vehicle can't be read now; those of others can. */
  const occupied = computed(() => job.value !== null && job.value.systemId === vehicle.value?.system_id)

  /** Progress the core reports for the job's vehicle. */
  const transfer = computed(
    () => gcs.snapshot.vehicles.find((v) => v.system_id === job.value?.systemId)?.file_transfer ?? null,
  )
  /** 0 to 100; `null` while it can't be told. */
  const percent = computed(() => {
    const now = job.value
    if (!now || now.kind === 'search') return null
    const done = transfer.value?.task === now.kind ? transfer.value.done : 0
    const total = transfer.value?.task === now.kind ? transfer.value.total : null
    const share = now.bytesTotal
      ? (now.bytesBefore + done) / now.bytesTotal
      : (now.index + (total ? done / total : 0)) / now.count
    return Math.min(100, share * 100)
  })

  function step(patch: Partial<FileJob>) {
    if (job.value) job.value = { ...job.value, ...patch }
  }

  async function runJob<T>(
    kind: FileJob['kind'],
    systemId: number,
    work: () => Promise<T>,
    count = 1,
  ): Promise<T> {
    job.value = {
      kind,
      systemId,
      name: '',
      index: 0,
      count,
      bytesBefore: 0,
      bytesTotal: null,
      stopping: false,
    }
    try {
      // A folder still being read would refuse the job.
      if (running.has(systemId)) {
        turns.set(systemId, (turns.get(systemId) ?? 0) + 1)
        update(systemId, { reading: false })
        await vehicleFilesCancel(systemId).catch(() => undefined)
        await running.get(systemId)?.catch(() => undefined)
      }
      return await work()
    } finally {
      job.value = null
    }
  }

  async function pick<T>(dialog: () => Promise<T>): Promise<T> {
    picking.value = true
    try {
      return await dialog()
    } finally {
      picking.value = false
    }
  }

  async function stop() {
    const now = job.value
    if (!now) return
    step({ stopping: true })
    try {
      await vehicleFilesCancel(now.systemId)
    } catch (error) {
      step({ stopping: false })
      fail(t('files.toast.stopFailed'), errorMessage(error))
    }
  }

  function fail(title: string, description: string) {
    useToastStore().push({ tone: 'bad', title, description })
  }

  interface Failure {
    name: string
    error: FileError
  }
  const failureText = ({ name, error }: Failure) =>
    name ? t('files.toast.failure', { name, why: fileErrorText(error) }) : fileErrorText(error)

  /** Says how a transfer of several files ended. */
  function report(what: 'download' | 'upload', done: string[], count: number, failures: Failure[]) {
    const toasts = useToastStore()
    const stopped = failures.some((f) => f.error.kind === 'cancelled')
    if (stopped && done.length === 0) return
    const complete = failures.length === 0
    toasts.push({
      tone: complete ? 'ok' : done.length > 0 ? 'warn' : 'bad',
      title: complete
        ? done.length === 1
          ? t(`files.toast.${what}One`, { name: done[0] })
          : t(`files.toast.${what}Many`, { count: done.length })
        : done.length === 0 && count === 1
          ? t(`files.toast.${what}FailedOne`, { name: failures[0]!.name })
          : t(`files.toast.${what}Part`, { done: done.length, count }),
      description: complete
        ? undefined
        : [
            ...failures.slice(0, 3).map(failureText),
            ...(failures.length > 3 ? [t('files.toast.more', { count: failures.length - 3 })] : []),
          ].join(' '),
    })
  }

  // ---- downloads --------------------------------------------------------------
  interface Wanted {
    file: VehicleFile
    names: string[]
  }

  async function downloadAll(systemId: number, picked: readonly VehicleFile[], target: LocalPick) {
    const wanted: Wanted[] = []
    for (const item of picked) {
      if (job.value?.stopping) return
      if (!item.is_dir) {
        wanted.push({ file: item, names: [item.name] })
        continue
      }
      step({ kind: 'search', name: item.name })
      const found = await vehicleFilesSearch(systemId, [item.path])
      if (found.outcome === 'failed') return failBefore(item.name, found.error)
      const inside = found.files.map((file) => ({ file, names: namesBelow(item.path, file.path) }))
      const made = await localFolderMake(
        target.id,
        item.name,
        inside.filter((i) => i.file.is_dir).map((i) => i.names),
      )
      if (made.outcome === 'failed') return failBefore(item.name, made.error)
      for (const { file, names } of inside) {
        if (!file.is_dir) wanted.push({ file, names: [made.name, ...names] })
      }
    }
    if (wanted.length === 0) {
      useToastStore().push({ tone: 'ok', title: t('files.toast.emptyFolders') })
      return
    }

    const sizes = wanted.map((w) => w.file.size_bytes)
    const bytesTotal = sizes.includes(null) ? null : sizes.reduce<number>((sum, s) => sum + (s ?? 0), 0)
    step({ kind: 'download', count: wanted.length, bytesTotal })
    const done: string[] = []
    const failures: Failure[] = []
    let bytesBefore = 0
    for (const [index, { file, names }] of wanted.entries()) {
      step({ name: file.name, index, bytesBefore })
      const result = job.value?.stopping
        ? ({ outcome: 'failed', error: { kind: 'cancelled' } } as const)
        : await vehicleFileDownload(systemId, file.path, target.id, names)
      if (result.outcome === 'done') done.push(result.file_name)
      else {
        failures.push({ name: file.name, error: result.error })
        if (!ONE_FILE.has(result.error.kind)) break
      }
      bytesBefore += file.size_bytes ?? 0
    }
    report('download', done, wanted.length, failures)
  }

  function failBefore(name: string, error: FileError) {
    if (error.kind === 'cancelled') return
    fail(t('files.toast.downloadFailedOne', { name }), fileErrorText(error))
  }

  /** Asks where to, then downloads the files, and folders with all they hold. */
  async function download(picked: readonly VehicleFile[]) {
    const systemId = vehicle.value?.system_id
    if (systemId === undefined || busy.value || picked.length === 0) return
    try {
      const target = await pick(() => localFolderPick(t('files.dialog.downloadTo')))
      if (target) await runJob('download', systemId, () => downloadAll(systemId, picked, target))
    } catch (error) {
      fail(t('files.toast.downloadFailed'), errorMessage(error))
    }
  }

  // ---- uploads ----------------------------------------------------------------
  /** Asks for files to put into the folder shown; `null` if there is nothing to upload. */
  async function planUpload(): Promise<UploadPlan | null> {
    const systemId = vehicle.value?.system_id
    const { path, files } = folder.value
    if (systemId === undefined || busy.value || files === null) return null
    try {
      const picks = await pick(() => localFilesPick(t('files.dialog.upload')))
      if (picks.length === 0) return null
      // The vehicle's card does not tell "A.lua" from "a.lua".
      const there = new Map(files.map((f) => [f.name.toLowerCase(), f]))
      const inTheWay = picks.filter((p) => there.get(p.name.toLowerCase())?.is_dir)
      for (const { name } of inTheWay) {
        fail(t('files.toast.uploadFailedOne', { name }), t('files.problem.folderInTheWay'))
      }
      const free = picks.filter((p) => !inTheWay.includes(p))
      if (free.length === 0) return null
      // An upload goes by its name with `.part` until it is complete.
      const inPlaceOf = (name: string) =>
        [name, `${name}.part`].flatMap((n) => there.get(n.toLowerCase())?.name ?? [])
      const taken = free.map((p) => p.name).filter((name) => inPlaceOf(name).length > 0)
      // Another vehicle is shown since the file dialog opened.
      if (systemId !== vehicle.value?.system_id) {
        fail(t('files.toast.uploadFailed'), t('files.problem.otherVehicle'))
        return null
      }
      return { systemId, folder: path, picks: free, taken, replaced: taken.flatMap(inPlaceOf) }
    } catch (error) {
      fail(t('files.toast.uploadFailed'), errorMessage(error))
      return null
    }
  }

  async function uploadAll({ systemId, folder: into, picks, taken }: UploadPlan) {
    const done: string[] = []
    const failures: Failure[] = []
    for (const [index, { id, name }] of picks.entries()) {
      step({ name, index })
      const path = joinPath(into, name)
      const result = job.value?.stopping
        ? ({ outcome: 'failed', error: { kind: 'cancelled' } } as const)
        : await vehicleFileUpload(systemId, id, path, taken.includes(name))
      if (result.outcome === 'done') {
        done.push(name)
      } else {
        failures.push({ name, error: result.error })
        if (!ONE_FILE.has(result.error.kind)) break
      }
    }
    report('upload', done, picks.length, failures)
    // After the last file, so the parameters are not read in between.
    if (done.some((name) => isScript(joinPath(into, name)))) markScripts(systemId)
  }

  /** Uploads what was planned. Only names in `taken` are replaced. */
  async function upload(plan: UploadPlan) {
    if (busy.value) return
    try {
      await runJob('upload', plan.systemId, () => uploadAll(plan), plan.picks.length)
    } catch (error) {
      fail(t('files.toast.uploadFailed'), errorMessage(error))
    }
    await showAgain(plan.systemId)
  }

  // ---- changes ----------------------------------------------------------------
  /** The folder of this vehicle again, after something in it changed. */
  async function showAgain(systemId: number) {
    const path = folders.value.get(systemId)?.path
    if (path !== undefined) await read(systemId, path)
  }

  /** Looks at what is inside the picked folders, for the question before deleting. */
  async function planRemoval(picked: readonly VehicleFile[]): Promise<RemovalPlan | null> {
    const systemId = vehicle.value?.system_id
    if (systemId === undefined || busy.value || picked.length === 0) return null
    const plan: RemovalPlan = { systemId, picked: [...picked], inside: [] }
    const inFolders = picked.filter((f) => f.is_dir).map((f) => f.path)
    if (inFolders.length === 0) return plan
    try {
      const found = await runJob('search', systemId, () => vehicleFilesSearch(systemId, inFolders))
      if (found.outcome === 'done') return { ...plan, inside: found.files }
      if (found.error.kind !== 'cancelled') fail(t('files.toast.searchFailed'), fileErrorText(found.error))
    } catch (error) {
      fail(t('files.toast.searchFailed'), errorMessage(error))
    }
    return null
  }

  async function remove({ systemId, picked, inside }: RemovalPlan) {
    if (busy.value) return
    const all = [...picked, ...inside]
    const items = all.map(({ path, is_dir }) => ({ path, is_dir }))
    try {
      const result = await runJob('change', systemId, () =>
        vehicleFilesChange(systemId, { kind: 'remove', items }),
      )
      const gone = result.outcome === 'done' ? all.length : result.done
      if (gone > 0 && all.some((f) => isScript(f.path))) markScripts(systemId)
      if (result.outcome === 'done') {
        useToastStore().push({
          tone: 'ok',
          title:
            all.length === 1
              ? t('files.toast.deletedOne', { name: all[0]!.name })
              : t('files.toast.deletedMany', { count: all.length }),
        })
      } else if (result.error.kind !== 'cancelled' || gone > 0) {
        fail(t('files.toast.deletedPart', { done: gone, count: all.length }), fileErrorText(result.error))
      }
    } catch (error) {
      fail(t('files.toast.deleteFailed'), errorMessage(error))
    }
    await showAgain(systemId)
  }

  /** One change from a dialog, which shows the problem itself; `null` if it worked. */
  async function change(systemId: number, what: FileChange): Promise<string | null> {
    if (busy.value) return t('files.problem.busy')
    try {
      const result = await runJob('change', systemId, () => vehicleFilesChange(systemId, what))
      if (result.outcome === 'failed') return fileErrorText(result.error)
    } catch (error) {
      return errorMessage(error)
    }
    void showAgain(systemId)
    return null
  }

  async function rename(systemId: number, file: VehicleFile, name: string): Promise<string | null> {
    const to = joinPath(file.path.slice(0, file.path.lastIndexOf('/')), name)
    const problem = await change(systemId, { kind: 'rename', from: file.path, to })
    const loaded = (path: string) => (file.is_dir ? inScripts(`${path}/`) : isScript(path))
    if (problem === null && (loaded(file.path) || loaded(to))) markScripts(systemId)
    return problem
  }

  function createFolder(systemId: number, path: string): Promise<string | null> {
    return change(systemId, { kind: 'create_folder', path })
  }

  // ---- scripts ----------------------------------------------------------------
  /** Vehicles whose scripts changed, with the number of reboots seen then. */
  const scriptsAt = shallowRef<ReadonlyMap<number, number>>(new Map())

  function markScripts(systemId: number) {
    const reboots = gcs.snapshot.vehicles.find((v) => v.system_id === systemId)?.reboots
    if (reboots !== undefined) scriptsAt.value = new Map(scriptsAt.value).set(systemId, reboots)
  }

  /** The active vehicle still runs the scripts from before a change. A reboot loads them too. */
  const scriptsChanged = computed(
    () => vehicle.value !== null && scriptsAt.value.get(vehicle.value.system_id) === vehicle.value.reboots,
  )

  async function restartScripts() {
    const v = vehicle.value
    if (!v) return
    const label = t('files.scripts.restart')
    if (!(await useFlightStore().run(v.system_id, { kind: 'restart_scripts' }, label))) return
    const next = new Map(scriptsAt.value)
    next.delete(v.system_id)
    scriptsAt.value = next
  }

  return {
    vehicle,
    folder,
    places,
    open,
    refresh,
    job,
    busy,
    occupied,
    picking,
    transfer,
    percent,
    stop,
    download,
    planUpload,
    upload,
    planRemoval,
    remove,
    rename,
    createFolder,
    scriptsChanged,
    restartScripts,
  }
})

/**
 * Folders first, each by name with numbers in order. At the top of the card
 * newer firmware also lists its "@" places, which have their own buttons.
 */
function shown(path: string, files: readonly VehicleFile[]): VehicleFile[] {
  const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })
  return files
    .filter((f) => path !== CARD || !f.name.startsWith('@'))
    .sort((a, b) => Number(b.is_dir) - Number(a.is_dir) || byName.compare(a.name, b.name))
}
