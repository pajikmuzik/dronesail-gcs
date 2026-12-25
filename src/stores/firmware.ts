import { defineStore } from 'pinia'
import { computed, ref, shallowRef, watch } from 'vue'
import {
  firmwareDownload,
  firmwareFlash,
  firmwareFlashCancel,
  firmwareFlashDismiss,
  firmwareList,
  firmwareListUpdate,
  firmwarePick,
  firmwareReleases,
  subscribeFlash,
  type FirmwareError,
  type FirmwareFile,
  type FirmwareFileResult,
  type FirmwareList,
  type FirmwareListResult,
  type FirmwareRelease,
  type FirmwareVehicle,
  type FlashError,
  type FlashStatus,
} from '@/services/firmwareApi'
import { errorMessage } from '@/services/settingsApi'
import {
  firmwareOf,
  flashPorts,
  suggestBoard,
  vehiclesOnPort,
} from '@/features/settings/firmware/firmwareView'
import { fileSize } from '@/features/logs/logText'
import { useGcsStore } from '@/stores/gcs'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

export type FirmwareSource = 'ardupilot' | 'file'

/** Why the board cannot be flashed as things are. */
export type FlashBlocker = 'armed' | 'several' | 'wrong_board'

/**
 * Firmware (ADR 0017): which board, which file, and the flash. The core
 * checks the file, holds it and runs the flash, which goes on when the page
 * is left; this store keeps the choices and mirrors the flash.
 */
export const useFirmwareStore = defineStore('firmware', () => {
  const gcs = useGcsStore()
  const t = i18n.global.t

  // ---- the flash --------------------------------------------------------------
  const status = shallowRef<FlashStatus>({ state: 'idle' })
  const flashing = computed(() => status.value.state === 'running')
  /** The page shows how a flash ends; elsewhere a toast does. */
  const pageOpen = ref(false)
  let subscribed = false

  function onStatus(next: FlashStatus) {
    const before = status.value
    status.value = next
    if (before.state !== 'running' || next.state === 'running') return
    // The board is back on a port, maybe under another name.
    void gcs.refreshPorts()
    if (pageOpen.value) return
    if (next.state === 'done') {
      const { title, lines } = doneText(next)
      // Something is left to do: that must not fade away unread.
      if (next.restarted) useToastStore().push({ tone: 'ok', title })
      else useToastStore().push({ tone: 'warn', title, description: lines.join(' '), timeoutMs: null })
    } else if (next.state === 'failed') {
      const { title, lines } = failedText(next)
      useToastStore().push({ tone: 'bad', title, description: lines.join(' ') })
    }
  }

  // ---- the board --------------------------------------------------------------
  const ports = computed(() => flashPorts(gcs.serialPorts))
  /** `undefined`: the pilot has not chosen; `null`: wait for a board to be plugged in. */
  const pickedPort = ref<string | null>()
  const port = computed<string | null>(() => {
    const there = (name: string) => ports.value.some((p) => p.name === name)
    // A chosen port that is gone never becomes another board's.
    if (pickedPort.value !== undefined)
      return pickedPort.value !== null && there(pickedPort.value) ? pickedPort.value : null
    const connected = ports.value.filter((p) => vehiclesOnPort(p.name, gcs.links, gcs.vehicles).length > 0)
    const boards =
      connected.length > 0 ? connected : ports.value.filter((p) => p.hint === 'flight_controller')
    return boards.length === 1 ? boards[0]!.name : null
  })
  const portInfo = computed(() => ports.value.find((p) => p.name === port.value) ?? null)
  const onPort = computed(() =>
    port.value === null ? [] : vehiclesOnPort(port.value, gcs.links, gcs.vehicles),
  )
  /** The vehicle that will be restarted and flashed, when it is connected. */
  const target = computed(() => (onPort.value.length === 1 ? onPort.value[0]! : null))

  // ---- ArduPilot's list -------------------------------------------------------
  const list = shallowRef<FirmwareList | null>(null)
  const listBusy = ref(false)
  const listError = shallowRef<FirmwareError | null>(null)
  const boards = computed(() => list.value?.boards ?? [])

  async function readList(read: () => Promise<FirmwareListResult>) {
    if (listBusy.value) return
    listBusy.value = true
    listError.value = null
    try {
      const result = await read()
      if (result.outcome === 'done') list.value = result.list
      else listError.value = result.error
    } catch (error) {
      listError.value = { kind: 'network', message: errorMessage(error) }
    } finally {
      listBusy.value = false
    }
  }
  const updateList = () => readList(firmwareListUpdate)

  // ---- the choice -------------------------------------------------------------
  const source = ref<FirmwareSource>('ardupilot')
  const suggestion = computed(() =>
    suggestBoard(boards.value, target.value?.board_id ?? null, portInfo.value),
  )
  const pickedPlatform = ref<string | null>(null)
  const board = computed(() => {
    const platform = pickedPlatform.value ?? suggestion.value?.platform
    return boards.value.find((b) => b.platform === platform) ?? null
  })

  const releases = shallowRef<FirmwareRelease[]>([])
  watch(
    // The list again: a new one can hold other releases of the same board.
    [() => board.value?.platform, list],
    async ([platform], [before]) => {
      // An updated list often has the same releases: the checked file stays.
      if (platform !== before) releases.value = []
      if (!platform) return
      try {
        const found = await firmwareReleases(platform)
        if (board.value?.platform === platform) releases.value = found
      } catch (error) {
        listError.value = { kind: 'network', message: errorMessage(error) }
      }
    },
    { immediate: true },
  )

  const vehicles = computed(() => [...new Set(releases.value.map((r) => r.vehicle))])
  const pickedVehicle = ref<FirmwareVehicle | null>(null)
  const vehicle = computed<FirmwareVehicle | null>(() => {
    const now = target.value ? firmwareOf(target.value) : null
    const wanted = [pickedVehicle.value, now, 'copter' as const]
    return wanted.find((v) => v !== null && vehicles.value.includes(v)) ?? vehicles.value[0] ?? null
  })
  const versions = computed(() => releases.value.filter((r) => r.vehicle === vehicle.value))
  const pickedPath = ref<string | null>(null)
  const release = computed(
    () =>
      versions.value.find((r) => r.path === pickedPath.value) ??
      versions.value.find((r) => r.channel === 'stable') ??
      versions.value[0] ??
      null,
  )

  // ---- the file ---------------------------------------------------------------
  /** The file the core has checked and holds. Always the one the choices above name. */
  const file = shallowRef<FirmwareFile | null>(null)
  const preparing = ref(false)
  const fileError = shallowRef<FirmwareError | null>(null)

  /** The version too: a path like `stable` holds a newer one later. */
  const releaseKey = () => {
    const r = source.value === 'ardupilot' ? release.value : null
    return r ? `${r.path} ${r.version} ${r.git_sha}` : null
  }
  watch([source, releaseKey], () => {
    file.value = null
    fileError.value = null
  })

  async function prepare(get: () => Promise<FirmwareFileResult>) {
    if (preparing.value || flashing.value) return
    preparing.value = true
    fileError.value = null
    const chosen = () => `${source.value} ${releaseKey()}`
    const before = chosen()
    try {
      const result = await get()
      if (before !== chosen()) return
      if (result.outcome === 'ready') file.value = result.file
      else if (result.outcome === 'failed') {
        file.value = null
        fileError.value = result.error
      }
    } catch (error) {
      fileError.value = { kind: 'file', message: errorMessage(error) }
    } finally {
      preparing.value = false
    }
  }
  function download() {
    const now = release.value
    // While the list is updated, the version shown may be about to change.
    if (!now || listBusy.value) return Promise.resolve()
    // What was a suggestion is a choice from here on: the flash closes the
    // vehicle's link, and the file must not go with the suggestion.
    pickedPlatform.value = now.platform
    pickedVehicle.value = now.vehicle
    pickedPath.value = now.path
    return prepare(() => firmwareDownload(now.path))
  }
  const pickFile = () => prepare(() => firmwarePick(t('firmware.file.pickTitle')))

  // ---- start ------------------------------------------------------------------
  const blocker = computed<FlashBlocker | null>(() => {
    if (onPort.value.some((v) => v.armed)) return 'armed'
    if (onPort.value.length > 1) return 'several'
    const id = target.value?.board_id ?? null
    return id !== null && file.value !== null && file.value.board_id !== id ? 'wrong_board' : null
  })
  const canFlash = computed(
    () => file.value !== null && !preparing.value && status.value.state === 'idle' && blocker.value === null,
  )
  /** Changes with anything the pilot is asked to confirm. */
  const confirmKey = computed(() =>
    JSON.stringify([file.value?.id, port.value, target.value?.system_id, canFlash.value]),
  )

  async function flash(dryRun: boolean) {
    const ready = file.value
    if (!ready || !canFlash.value) return
    let error: FlashError | null
    try {
      error = await firmwareFlash({ file_id: ready.id, port: port.value, dry_run: dryRun })
    } catch (e) {
      error = { kind: 'core', message: errorMessage(e) }
    }
    if (error) {
      useToastStore().push({
        tone: 'bad',
        title: t(dryRun ? 'firmware.failed.test' : 'firmware.failed.flash'),
        description: flashErrorText(error),
      })
    }
  }

  async function attempt(run: () => Promise<void>) {
    try {
      await run()
    } catch (error) {
      useToastStore().push({
        tone: 'bad',
        title: t('firmware.actionFailed'),
        description: errorMessage(error),
      })
    }
  }
  const cancel = () => attempt(firmwareFlashCancel)
  const dismiss = () => attempt(firmwareFlashDismiss)

  /** Mirrors the flash, from the start of the app. */
  async function follow() {
    if (subscribed) return
    subscribed = true
    await attempt(() =>
      subscribeFlash(onStatus).catch((error: unknown) => {
        subscribed = false
        throw error
      }),
    )
  }

  /** Called when the page opens. */
  async function open() {
    void gcs.refreshPorts()
    await follow()
    if (!list.value) await readList(firmwareList)
  }

  // ---- words ------------------------------------------------------------------
  function boardName(boardId: number): string {
    const names = boards.value.filter((b) => b.board_id === boardId).map((b) => b.platform)
    names.sort((a, b) => a.length - b.length)
    return names[0]
      ? t('firmware.boardNamed', { name: names[0], id: boardId })
      : t('firmware.boardNumber', { id: boardId })
  }

  /** What the checked file is for, in its own words: several builds share a board number. */
  const fileFor = computed(() => {
    const f = file.value
    if (!f) return '—'
    const name = f.release?.platform ?? f.board_name
    return name
      ? t('firmware.boardNamed', { name, id: f.board_id })
      : t('firmware.boardNumber', { id: f.board_id })
  })

  function doneText(s: Extract<FlashStatus, { state: 'done' }>): { title: string; lines: string[] } {
    const line = !s.restarted ? 'notRestarted' : s.dry_run ? 'testText' : 'flashText'
    return {
      title: t(s.dry_run ? 'firmware.done.test' : 'firmware.done.flash'),
      lines: [t(`firmware.done.${line}`)],
    }
  }

  function failedText(s: Extract<FlashStatus, { state: 'failed' }>): { title: string; lines: string[] } {
    // Written and checked, and most likely fine: "no firmware" would be wrong.
    if (s.error.kind === 'start_unconfirmed')
      return { title: t('firmware.failed.unconfirmed'), lines: [flashErrorText(s.error)] }
    const title = s.erased ? 'erased' : s.dry_run ? 'test' : 'flash'
    return {
      title: t(`firmware.failed.${title}`),
      lines: [
        flashErrorText(s.error),
        t(s.erased ? 'firmware.failed.erasedText' : 'firmware.failed.untouched'),
      ],
    }
  }

  function errorText(error: FirmwareError): string {
    switch (error.kind) {
      case 'network':
      case 'bad_list':
      case 'file':
        return t(`firmware.error.${error.kind}`, { message: error.message })
      case 'too_large':
        return t('firmware.error.too_large', { size: fileSize(error.max_bytes) })
      case 'bad_file':
        return error.problem.kind === 'field'
          ? t('firmware.error.bad_file.field', { name: error.problem.name })
          : t(`firmware.error.bad_file.${error.problem.kind}`)
      case 'mismatch':
        return t(`firmware.error.mismatch.${error.what}`)
      default:
        return t(`firmware.error.${error.kind}`)
    }
  }

  function flashErrorText(error: FlashError): string {
    switch (error.kind) {
      case 'reboot_refused':
        return t('firmware.flashError.reboot_refused', { result: t(`flight.rejection.${error.result}`) })
      case 'several_boards':
        return t('firmware.flashError.several_boards', { count: error.count })
      case 'port':
        return t('firmware.flashError.port', { port: error.port, message: error.message })
      case 'wrong_board':
        return t('firmware.flashError.wrong_board', {
          board: boardName(error.board_id),
          firmware: boardName(error.firmware_board_id),
        })
      case 'too_large':
        return t('firmware.flashError.too_large', {
          needed: fileSize(error.needed_bytes),
          room: fileSize(error.room_bytes),
        })
      case 'unknown_bootloader':
        return t('firmware.flashError.unknown_bootloader', { rev: error.rev })
      case 'no_reply':
      case 'bad_reply':
      case 'bad_checksum':
        return t(`firmware.flashError.${error.kind}`, { stage: t(`firmware.stage.${error.stage}`) })
      case 'refused':
        return t(`firmware.flashError.refused.${error.refusal}`, {
          stage: t(`firmware.stage.${error.stage}`),
        })
      case 'core':
      case 'no_port_list':
        return t(`firmware.flashError.${error.kind}`, { message: error.message })
      default:
        return t(`firmware.flashError.${error.kind}`)
    }
  }

  return {
    status,
    flashing,
    pageOpen,
    ports,
    pickedPort,
    port,
    onPort,
    target,
    list,
    listBusy,
    listError,
    boards,
    updateList,
    source,
    suggestion,
    pickedPlatform,
    board,
    vehicles,
    pickedVehicle,
    vehicle,
    versions,
    pickedPath,
    release,
    file,
    preparing,
    fileError,
    download,
    pickFile,
    blocker,
    canFlash,
    confirmKey,
    flash,
    cancel,
    dismiss,
    follow,
    open,
    boardName,
    fileFor,
    doneText,
    failedText,
    errorText,
    flashErrorText,
  }
})
