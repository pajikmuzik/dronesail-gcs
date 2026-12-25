import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { fileErrorText } from '@/features/settings/files/filePaths'
import { i18n } from '@/i18n'
import {
  quicktuneInstall,
  quicktuneOffer,
  type QuickTuneError,
  type QuickTuneOffer,
} from '@/services/quicktuneApi'
import { errorMessage } from '@/services/settingsApi'
import { useFlightStore } from './flight'
import { useGcsStore } from './gcs'
import { lastAt, useMessagesStore } from './messages'
import { useParamsStore } from './params'

/** The parts of the installation, in order. */
export const STAGES = ['scripting', 'store', 'restart', 'enable'] as const
export type Stage = (typeof STAGES)[number]

interface Job {
  systemId: number
  /** The flight controller it began on: another one may answer behind the same radio. */
  board: string | null
  stage: Stage
  running: boolean
  /** Why it stopped, for the pilot. */
  failure: string | null
  /** There is a script on the card already: the pilot decides what happens to it. */
  asks: boolean
  /** The script is stored also when one runs already. */
  again: boolean
  /** Stored, but not seen running yet. */
  stored: boolean
  /** At this number of reboots something changed that needs one more. */
  rebootAt: number | null
}

const REBOOT_TIMEOUT_MS = 90_000
const READ_TIMEOUT_MS = 180_000
const LOADED_TIMEOUT_MS = 15_000
const LOADED_TEXT = /quicktune .*loaded/i
/** ArduPilot's own spelling (`lua_scripts.cpp`). */
const MEMORY_TEXT = /insuff?icc?i?ent memory/i
/** ArduPilot sends every script error like this, as critical (`set_and_print_new_error_message`). */
const SCRIPT_ERROR = /^Lua: /
const READ_ATTEMPTS = 3

export interface Start {
  /** Store the script also when one runs already. */
  again?: boolean
  /** The pilot's answer about a script on the card. */
  existing?: 'replace' | 'keep'
}

/** Ends an installation with a text for the pilot. */
class Stopped extends Error {}

/**
 * Puts ArduPilot's QuickTune script on the active vehicle (ADR 0029):
 * scripting on and a reboot, download and store, restart the scripts, turn
 * QuickTune on. Disarmed only, checked before every part. It lives in a store
 * because the reboot takes the page away. After a failure it goes on from
 * the part that failed.
 */
export const useQuickTuneStore = defineStore('quicktune', () => {
  const t = i18n.global.t
  const gcs = useGcsStore()
  const params = useParamsStore()
  const flight = useFlightStore()
  const messages = useMessagesStore()

  const vehicle = computed(() => gcs.activeVehicle)
  const param = (name: string) => params.current?.params.find((p) => p.name === name)?.value ?? null

  // ---- the script that fits ---------------------------------------------------
  const offer = ref<QuickTuneOffer | null>(null)
  watch(
    [() => vehicle.value?.system_id, () => vehicle.value?.firmware_version, () => vehicle.value?.class],
    async ([systemId], _, onCleanup) => {
      let old = false
      onCleanup(() => (old = true))
      offer.value = null
      if (systemId === undefined) return
      try {
        const found = await quicktuneOffer(systemId)
        if (!old) offer.value = found
      } catch {
        if (!old) offer.value = { kind: 'unknown_firmware' }
      }
    },
    { immediate: true },
  )

  // ---- the installation -------------------------------------------------------
  const last = ref<Job | null>(null)
  const otherBoard = (j: Job) => {
    const now = vehicle.value?.unique_id ?? null
    return now !== null && j.board !== null && now !== j.board
  }
  /** The installation on the active vehicle, running or stopped. */
  const job = computed(() =>
    last.value && last.value.systemId === vehicle.value?.system_id && !otherBoard(last.value)
      ? last.value
      : null,
  )
  /** One is running, maybe on another vehicle. */
  const running = computed(() => last.value?.running ?? false)

  const stop = (key: string): never => {
    throw new Stopped(t(`quicktune.problem.${key}`))
  }
  function check(j: Job) {
    const v = vehicle.value
    if (!v || v.system_id !== j.systemId || otherBoard(j)) return stop('otherVehicle')
    if (v.stale) return stop('offline')
    if (v.armed) return stop('armed')
    return v
  }

  function waitUntil(condition: () => boolean, timeoutMs: number): Promise<boolean> {
    return new Promise((resolve) => {
      let end: (() => void) | null = null
      const finish = (met: boolean) => {
        clearTimeout(timer)
        end?.()
        resolve(met)
      }
      const timer = setTimeout(() => finish(false), timeoutMs)
      end = watch(condition, (met) => met && finish(true))
      if (condition()) finish(true)
    })
  }

  /** The vehicle's own list, read again when `again` or when it is out of date. */
  async function readParams(j: Job, again: boolean) {
    const idle = () => {
      const v = vehicle.value
      return !!v && !v.stale && !v.starting && !params.busy
    }
    let wanted = again
    for (let i = 0; i < READ_ATTEMPTS; i += 1) {
      if (!(await waitUntil(idle, READ_TIMEOUT_MS))) stop('offline')
      check(j)
      if (!wanted && params.current && !params.outdated) return
      if (await params.download()) wanted = false
    }
    if (wanted || !params.current || params.outdated) stop('read')
  }

  async function write(j: Job, name: string, value: number) {
    check(j)
    if ((await params.write(name, value, { quiet: true, systemId: j.systemId })) !== null)
      throw new Stopped(t('quicktune.problem.write', { name }))
  }

  async function turnScriptingOn(j: Job) {
    const enabled = param('SCR_ENABLE')
    if (enabled === null) stop('noScripting')
    if (enabled === 0) {
      await write(j, 'SCR_ENABLE', 1)
      j.rebootAt = check(j).reboots
    } else if (j.rebootAt === null && params.pendingReboot.includes('SCR_ENABLE')) {
      j.rebootAt = check(j).reboots
    }
    await reboot(j)
  }

  /** The reboot that `rebootAt` asks for, unless it happened already. */
  async function reboot(j: Job) {
    if (j.rebootAt !== null && check(j).reboots === j.rebootAt) {
      const label = t('flight.action.reboot')
      if (!(await flight.run(j.systemId, { kind: 'reboot' }, label, { quietAccept: true }))) stop('reboot')
      params.clearRebootNeeded(j.systemId)
      const back = () => {
        const v = vehicle.value
        return v?.system_id === j.systemId && v.reboots !== j.rebootAt && !v.stale && !v.starting
      }
      if (!(await waitUntil(back, REBOOT_TIMEOUT_MS))) stop('notBack')
    }
    j.rebootAt = null
  }

  function problem(error: QuickTuneError): string {
    if (error.kind === 'vehicle') return fileErrorText(error.error)
    if (error.kind === 'network') return t('quicktune.problem.network', { message: error.message })
    return t(`quicktune.problem.${error.kind}`)
  }

  /** Resolves `false` when the pilot has to decide about the script on the card. */
  async function store(j: Job, existing: 'replace' | 'keep' | null): Promise<boolean> {
    if (existing !== 'keep') {
      const result = await quicktuneInstall(j.systemId, existing === 'replace')
      if (result.outcome === 'failed') {
        const { error } = result
        if (error.kind === 'vehicle' && error.error.kind === 'exists') return false
        throw new Stopped(problem(error))
      }
    }
    // ArduPilot keeps the parameter table of a script that ran until a reboot, and another
    // release's script may need a larger one (`AP_Param::add_table`): it would stop at once.
    if (existing !== 'keep' && param('QUIK_ENABLE') !== null) j.rebootAt = check(j).reboots
    j.stored = true
    j.again = false
    return true
  }

  async function restart(j: Job) {
    await reboot(j)
    await readParams(j, false)
    check(j)
    const since = Date.now()
    const label = t('files.scripts.restart')
    if (!(await flight.run(j.systemId, { kind: 'restart_scripts' }, label, { quietAccept: true })))
      stop('restart')
    const recent = () => messages.list.filter((m) => m.system_id === j.systemId && lastAt(m) >= since)
    const loaded = () => recent().some((m) => LOADED_TEXT.test(m.text))
    const error = () =>
      recent().find((m) => m.severity === 'critical' && SCRIPT_ERROR.test(m.text))?.text ?? null
    await waitUntil(() => loaded() || error() !== null, LOADED_TIMEOUT_MS)
    // The script's parameters exist only since it runs.
    await readParams(j, true)
    // Its parameters alone prove nothing: they stay after the script died.
    const text = error()
    if (text === null && loaded() && param('QUIK_ENABLE') !== null) {
      j.stored = false
      return
    }
    // The file may be the reason, so the pilot can start it again or replace it.
    j.stored = false
    j.again = true
    j.asks = true
    if (text !== null && MEMORY_TEXT.test(text))
      throw new Stopped(t('quicktune.problem.memory', { size: param('SCR_HEAP_SIZE') ?? '—' }))
    if (text !== null) throw new Stopped(t('quicktune.problem.scriptError', { text }))
    stop('notRunning')
  }

  async function run(j: Job, existing: 'replace' | 'keep' | null) {
    j.stage = 'scripting'
    check(j)
    await readParams(j, false)
    await turnScriptingOn(j)
    await readParams(j, false)
    check(j)
    if (!j.stored && (j.again || param('QUIK_ENABLE') === null)) {
      j.stage = 'store'
      if (!(await store(j, existing))) {
        j.asks = true
        return
      }
    }
    if (j.stored) {
      j.stage = 'restart'
      await restart(j)
    }
    j.stage = 'enable'
    if ((param('QUIK_ENABLE') ?? 0) < 1) await write(j, 'QUIK_ENABLE', 1)
    last.value = null
  }

  /** Whether the flight controller restarts on the way, for the question before it. */
  function reboots(options: Start = {}): boolean {
    if (param('SCR_ENABLE') === 0 || params.pendingReboot.includes('SCR_ENABLE')) return true
    const now = job.value
    if (now && now.rebootAt !== null && now.rebootAt === vehicle.value?.reboots) return true
    const stores = !now?.stored && options.existing !== 'keep' && (options.again || now?.again)
    return !!stores && param('QUIK_ENABLE') !== null
  }

  /** Starts, or goes on after a failure or the pilot's answer. */
  async function start(options: Start = {}) {
    const v = vehicle.value
    if (!v || running.value || params.writeLock) return
    const from = job.value
    last.value = {
      systemId: v.system_id,
      board: v.unique_id ?? from?.board ?? null,
      stage: from?.stage ?? 'scripting',
      running: true,
      failure: null,
      asks: false,
      again: options.again ?? from?.again ?? false,
      stored: from?.stored ?? false,
      rebootAt: from?.rebootAt ?? null,
    }
    const j = last.value
    // Nobody else writes in between.
    const lock = Symbol('quicktune')
    params.setWriteLock(lock, true)
    params.taskRunning = true
    try {
      await run(j, options.existing ?? null)
    } catch (error) {
      j.failure = error instanceof Stopped ? error.message : errorMessage(error)
    } finally {
      j.running = false
      params.setWriteLock(lock, false)
      params.taskRunning = false
    }
  }

  return { offer, job, running, start, reboots }
})
