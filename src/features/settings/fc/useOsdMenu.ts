import { computed, onBeforeUnmount, ref, shallowRef, toValue, watch, type MaybeRefOrGetter } from 'vue'
import { useI18n } from 'vue-i18n'
import { osdMenuRead, osdMenuSet, type OsdMenuError, type OsdMenuLine } from '@/services/osdApi'
import { errorMessage } from '@/services/settingsApi'
import { useParamsStore } from '@/stores/params'
import { useToastStore } from '@/ui'

/**
 * The nine lines of parameter menu 5 or 6 (ADR 0014). Which parameter a line
 * changes is set by ArduPilot's own OSD message, not by parameters: the
 * vehicle looks the name up and stores its internal key. Every write is read
 * back. `screen` is `null` while no menu is shown.
 */
export function useOsdMenu(screen: MaybeRefOrGetter<number | null>) {
  const params = useParamsStore()
  const toasts = useToastStore()
  const { t } = useI18n()
  const lockKey = Symbol('osd-menu')

  /** `null` until read; a line without a parameter is `null`. */
  const lines = shallowRef<readonly (OsdMenuLine | null)[] | null>(null)
  const reading = ref(false)
  /** The line being written now. */
  const setting = ref<number | null>(null)
  const problem = ref<string | null>(null)

  const target = computed(() => {
    const at = toValue(screen)
    const v = params.vehicle
    return at === null || !v || !params.current ? null : { screen: at, systemId: v.system_id }
  })
  const isStill = (at: { screen: number; systemId: number }) =>
    target.value?.screen === at.screen && target.value.systemId === at.systemId

  const errorText = (error: OsdMenuError) => t(`fc.osd.menu.error.${error.kind}`)

  let reads = 0
  async function read() {
    const at = target.value
    if (!at || params.vehicle?.stale || params.busy || setting.value !== null) return
    // Only the newest read counts: the pilot may have gone to the other menu and back.
    const mine = ++reads
    reading.value = true
    problem.value = null
    try {
      const result = await osdMenuRead(at.systemId, at.screen)
      if (mine !== reads || !isStill(at)) return
      if (result.outcome === 'done') lines.value = result.lines
      else problem.value = errorText(result.error)
    } catch (error) {
      if (mine === reads && isStill(at)) problem.value = errorMessage(error)
    } finally {
      if (mine === reads) reading.value = false
    }
  }

  /**
   * Puts a parameter on line 1–9 and resolves to whether the vehicle kept
   * it. The caller has the pilot's confirmation (a hold when armed).
   */
  async function set(line: number, to: OsdMenuLine, held: boolean): Promise<boolean> {
    const at = target.value
    if (!at || setting.value !== null) return false
    setting.value = line
    params.setWriteLock(lockKey, true)
    let failure: string | null = null
    /** Refused half-way, the line may hold something new. */
    let refused = false
    try {
      const result = await osdMenuSet(at.systemId, at.screen, line, to, held)
      if (result.outcome === 'failed') {
        failure = errorText(result.error)
        refused = result.error.kind === 'armed'
      }
      const kept =
        result.outcome === 'done' ? result.lines[0] : 'line' in result.error ? result.error.line : undefined
      if (kept !== undefined && isStill(at) && lines.value)
        lines.value = lines.value.map((old, i) => (i === line - 1 ? kept : old))
    } catch (error) {
      failure = errorMessage(error)
    } finally {
      setting.value = null
      params.setWriteLock(lockKey, false)
      // The other menu was opened meanwhile and could not be read yet.
      if (lines.value === null || refused) void read()
    }
    toasts.push(
      failure === null
        ? { tone: 'ok', title: t('fc.osd.menu.done', { line, name: to.param }) }
        : { tone: 'bad', title: t('fc.osd.menu.failed', { line }), description: failure },
    )
    return failure === null
  }

  watch(
    () => (target.value ? `${target.value.systemId}/${target.value.screen}` : null),
    () => {
      reads += 1
      reading.value = false
      lines.value = null
      problem.value = null
      void read()
    },
    { immediate: true },
  )
  // A download was running, or the vehicle was silent, when the menu was opened.
  watch(
    () => params.busy || (params.vehicle?.stale ?? true),
    (blocked) => {
      if (!blocked && lines.value === null && !reading.value) void read()
    },
  )
  onBeforeUnmount(() => {
    reads += 1
  })

  return { lines, reading, setting, problem, read, set }
}
