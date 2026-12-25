import { ref, shallowRef, watch, type Ref } from 'vue'
import { logSeries, type LogSeries, type LogSpan } from '@/services/logsApi'
import { errorMessage } from '@/services/settingsApi'
import { fieldKey, useLogViewStore } from '@/stores/logView'
import { i18n } from '@/i18n'
import { useLatest } from './useLatest'

/** Samples per pixel: the lowest and the highest value of each. */
const POINTS_PER_PX = 2
/** Before the width is known, and in tests. */
const DEFAULT_WIDTH = 800

type ByKey = ReadonlyMap<string, LogSeries>

/**
 * Samples of the plotted fields for the part in view, thinned in Rust to the
 * plots' width. The values at `probe` are read separately at the exact time,
 * because thinning may drop that sample.
 */
export function useLogSamples(width: Ref<number>, probe: Ref<number>) {
  const view = useLogViewStore()

  /** With the part of the log they are of; the view may have moved on. */
  const samples = shallowRef<{ span: LogSpan; byKey: ByKey }>({ span: view.view, byKey: new Map() })
  const exact = shallowRef<ByKey>(new Map())
  /** Why the plots have no samples; `null` when they have. */
  const error = ref<string | null>(null)

  /** `null` when there is nothing to ask for. */
  async function read(span: LogSpan, points: number): Promise<ByKey | null> {
    const id = view.log?.id
    if (id === undefined || view.plotted.length === 0) return null
    const fields = view.plotted.map(({ message, field }) => ({ message, field }))
    const list = await logSeries(id, fields, span, points)
    if (!list) throw i18n.global.t('logs.gone')
    return new Map(list.map((s) => [fieldKey(s.field), s]))
  }

  // An answer is used even when the replay has moved on in the meantime:
  // slightly late is better than frozen.
  const load = useLatest(async () => {
    const span = view.view
    try {
      const byKey = await read(span, Math.round((width.value || DEFAULT_WIDTH) * POINTS_PER_PX))
      if (byKey) samples.value = { span, byKey }
      error.value = null
    } catch (e) {
      if (view.log) error.value = errorMessage(e)
    }
  })
  const loadExact = useLatest(async () => {
    const at = probe.value
    try {
      // An empty window: just the samples next to this time.
      exact.value = (await read({ start_s: at, end_s: at }, 4)) ?? new Map()
    } catch {
      // The plots show the reason; an old value must not stay.
      exact.value = new Map()
    }
  })

  watch([() => view.plotted, () => view.view, width], () => void load(), { immediate: true })
  watch([() => view.plotted, probe], () => void loadExact(), { immediate: true })

  function retry() {
    void load()
    void loadExact()
  }

  return { samples, exact, error, retry }
}
