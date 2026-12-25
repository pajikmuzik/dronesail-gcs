import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'
import {
  logClose,
  logExport,
  logOpenFile,
  logOpenSaved,
  type LogCsvContent,
  type LogFieldRef,
  type LogOpened,
  type LogSpan,
  type LogSummary,
  type SavedLog,
} from '@/services/logsApi'
import { errorMessage } from '@/services/settingsApi'
import { openErrorText } from '@/features/logs/logText'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/** A field on a plot. */
export interface PlottedField extends LogFieldRef {
  /** "ATT.Roll" */
  key: string
  unit: string | null
  /** Fields with the same plot id share a plot. */
  plot: string
  /** Colour, 0…5: the first one free in its plot, kept while it is plotted. */
  slot: number
}

/** As many as there are chart colours. */
export const MAX_FIELDS = 6
export const SPEEDS = [1, 2, 5, 10, 30] as const
/** Zooming in stops here. */
const MIN_WINDOW_S = 0.1

/** Plotted when a log opens and none of the last fields is in it. */
const DEFAULT_FIELDS: Record<LogSummary['format'], LogFieldRef[]> = {
  dataflash: [
    { message: 'ATT', field: 'Roll' },
    { message: 'ATT', field: 'Pitch' },
    { message: 'POS', field: 'RelHomeAlt' },
  ],
  telemetry: [
    { message: 'ATTITUDE', field: 'roll' },
    { message: 'ATTITUDE', field: 'pitch' },
    { message: 'GLOBAL_POSITION_INT', field: 'relative_alt' },
  ],
}

export const fieldKey = (f: LogFieldRef) => `${f.message}.${f.field}`

/**
 * The opened log: what is plotted, the part in view and the replay time.
 * All times are seconds from the start of the log.
 */
export const useLogViewStore = defineStore('logView', () => {
  const t = i18n.global.t

  const log = shallowRef<{ id: number; summary: LogSummary } | null>(null)
  const opening = ref(false)
  /** The Settings page the log was opened from; Back returns there. */
  const origin = ref<'vehicle' | 'saved'>('saved')
  const plotted = shallowRef<readonly PlottedField[]>([])
  const time = ref(0)
  const playing = ref(false)
  const speed = ref<number>(SPEEDS[0])
  const view = shallowRef<LogSpan>({ start_s: 0, end_s: 0 })

  const duration = computed(() => log.value?.summary.duration_s ?? 0)
  const zoomed = computed(() => view.value.start_s > 0 || view.value.end_s < duration.value)

  // ---- opening --------------------------------------------------------------
  function accept(result: LogOpened): boolean {
    if (result.outcome === 'cancelled') return false
    if (result.outcome === 'failed') {
      useToastStore().push({
        tone: 'bad',
        title: t('logs.toast.openFailed', { file: result.file_name }),
        description: openErrorText(result.error),
      })
      return false
    }
    const last = plotted.value
    log.value = { id: result.log_id, summary: result.summary }
    time.value = 0
    playing.value = false
    view.value = { start_s: 0, end_s: result.summary.duration_s }
    plotted.value = []
    for (const f of last) add(f)
    if (plotted.value.length === 0) for (const f of DEFAULT_FIELDS[result.summary.format]) add(f)
    return true
  }

  async function open(request: () => Promise<LogOpened>): Promise<boolean> {
    if (opening.value) return false
    opening.value = true
    try {
      return accept(await request())
    } catch (error) {
      useToastStore().push({
        tone: 'bad',
        title: t('logs.toast.openError'),
        description: errorMessage(error),
      })
      return false
    } finally {
      opening.value = false
    }
  }

  /** `true` when the log is open and can be shown. */
  const openSaved = (file: SavedLog, from: 'vehicle' | 'saved') => {
    origin.value = from
    return open(() => logOpenSaved(file))
  }
  const openFile = () => {
    origin.value = 'saved'
    return open(() => logOpenFile(t('logs.saved.openFileTitle'), t('logs.saved.fileFilter')))
  }

  /** Lets go of the log; what was plotted is remembered for the next one. */
  function close() {
    if (!log.value) return
    log.value = null
    playing.value = false
    // Nothing the pilot could do about a failure; opening another log frees it as well.
    void logClose().catch(() => undefined)
  }

  // ---- plotted fields ---------------------------------------------------------
  const full = computed(() => plotted.value.length >= MAX_FIELDS)
  const isPlotted = (f: LogFieldRef) => plotted.value.some((p) => p.key === fieldKey(f))

  function add(f: LogFieldRef) {
    if (full.value || isPlotted(f)) return
    const message = log.value?.summary.messages.find((m) => m.name === f.message)
    const field = message?.fields.find((x) => x.name === f.field)
    if (!field) return
    const plot = field.unit ? `unit ${field.unit}` : `message ${f.message}`
    const used = new Set(plotted.value.filter((p) => p.plot === plot).map((p) => p.slot))
    let slot = 0
    while (used.has(slot)) slot++
    plotted.value = [
      ...plotted.value,
      { message: f.message, field: f.field, key: fieldKey(f), unit: field.unit, plot, slot },
    ]
  }

  function remove(f: LogFieldRef) {
    plotted.value = plotted.value.filter((p) => p.key !== fieldKey(f))
  }

  function toggle(f: LogFieldRef) {
    if (isPlotted(f)) remove(f)
    else add(f)
  }

  function clearFields() {
    plotted.value = []
  }

  /** One entry per plot, in the order the first field of each was picked. */
  const plots = computed(() => {
    const byPlot = new Map<string, PlottedField[]>()
    for (const f of plotted.value) byPlot.set(f.plot, [...(byPlot.get(f.plot) ?? []), f])
    return [...byPlot].map(([id, fields]) => ({ id, unit: fields[0]!.unit, fields }))
  })

  // ---- the part in view -------------------------------------------------------
  function show(start: number, end: number) {
    const total = duration.value
    const width = Math.min(total, Math.max(MIN_WINDOW_S, end - start))
    const middle = (start + end) / 2
    const from = Math.min(Math.max(0, end - start < width ? middle - width / 2 : start), total - width)
    view.value = { start_s: from, end_s: from + width }
  }

  function showAll() {
    view.value = { start_s: 0, end_s: duration.value }
  }

  /** Zooms around the replay time if it is in view, else around the middle. */
  function zoom(factor: number) {
    const { start_s, end_s } = view.value
    const around = time.value >= start_s && time.value <= end_s ? time.value : (start_s + end_s) / 2
    show(around - (around - start_s) * factor, around + (end_s - around) * factor)
  }

  // ---- replay -----------------------------------------------------------------
  /** Goes to a time; the part in view follows when the time is outside of it. */
  function seek(to: number) {
    time.value = Math.min(Math.max(0, to), duration.value)
    const { start_s, end_s } = view.value
    if (time.value >= start_s && time.value <= end_s) return
    const width = end_s - start_s
    // Playing off the right edge turns the page; a jump lands in the middle.
    const start = playing.value ? time.value : time.value - width / 2
    show(start, start + width)
  }

  /** Moves the replay on; stops at the end. */
  function advance(seconds: number) {
    if (!playing.value) return
    seek(time.value + seconds * speed.value)
    if (time.value >= duration.value) playing.value = false
  }

  function togglePlay() {
    if (!playing.value && time.value >= duration.value) seek(0)
    playing.value = !playing.value
  }

  function nextSpeed() {
    const index = SPEEDS.findIndex((s) => s === speed.value)
    speed.value = SPEEDS[(index + 1) % SPEEDS.length]!
  }

  const mode = computed(
    () =>
      log.value?.summary.modes
        .filter((m) => m.span.start_s <= time.value && time.value <= m.span.end_s)
        .at(-1) ?? null,
  )
  /** `null` if the log does not say. */
  const armed = computed(
    () => log.value?.summary.armed?.some((s) => s.start_s <= time.value && time.value <= s.end_s) ?? null,
  )

  // ---- export -----------------------------------------------------------------
  /** `true` when a file was written. */
  async function exportCsv(content: LogCsvContent, visibleOnly: boolean): Promise<boolean> {
    const current = log.value
    if (!current) return false
    const toasts = useToastStore()
    const stem = current.summary.name.replace(/\.[^.]+$/, '')
    const what = content.kind === 'message' ? `-${content.message.replace(/[^\w-]+/g, '_')}` : ''
    try {
      const result = await logExport({
        log_id: current.id,
        content,
        window: visibleOnly ? view.value : null,
        title: t('logs.export.dialogTitle'),
        file_stem: `${stem}${what}`,
      })
      if (result.outcome === 'saved') {
        toasts.push({
          tone: 'ok',
          title: t('logs.toast.exported', { file: result.file_name }),
          description: t('logs.toast.exportedRows', { rows: result.rows ?? '—' }),
        })
        return true
      }
      if (result.outcome === 'gone') {
        toasts.push({ tone: 'bad', title: t('logs.toast.exportFailed'), description: t('logs.gone') })
      }
      return false
    } catch (error) {
      toasts.push({ tone: 'bad', title: t('logs.toast.exportFailed'), description: errorMessage(error) })
      return false
    }
  }

  return {
    log,
    opening,
    origin,
    openSaved,
    openFile,
    close,
    duration,
    plotted,
    plots,
    full,
    isPlotted,
    toggle,
    remove,
    clearFields,
    view,
    zoomed,
    show,
    showAll,
    zoom,
    time,
    playing,
    speed,
    seek,
    advance,
    togglePlay,
    nextSpeed,
    mode,
    armed,
    exportCsv,
  }
})
