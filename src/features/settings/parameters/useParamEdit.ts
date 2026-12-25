import { computed, nextTick, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Param, ParamMeta } from '@/services/paramsApi'
import {
  formatWithUnit,
  matchingOptions,
  metaWarnings,
  readParamInput,
  sameValue,
  valueText,
} from './paramView'

/** What an editor of one parameter is given (ADR 0007). */
export interface ParamEditProps {
  param: Param
  meta: ParamMeta | undefined
  /** Text typed but not written; `undefined` when the field shows the vehicle's value. */
  draft: string | undefined
  /** The last write of this draft failed: it waits for Write, it is not retried on every blur. */
  failed: boolean
  armed: boolean
  /** This parameter's write is running. */
  writing: boolean
  /** Writing is not possible now (another write runs, no live vehicle). */
  locked: boolean
}

export interface ParamEditEmit {
  draft: (text: string | null) => void
  /** `held`: the pilot held the button, as an armed vehicle needs. */
  write: (value: number, held: boolean) => void
}

/** How long an armed vehicle's write button has to be held. */
export const ARMED_HOLD_MS = 1500

/**
 * The write rules of one parameter, shared by the Parameters table row and
 * the settings cards so both behave the same (ADR 0007): typing makes a
 * draft; disarmed, a valid draft without warnings is written when the pilot
 * is done with it (Enter, an option picked, focus leaving the field); a
 * warned draft waits for Write, and on an armed vehicle every draft waits
 * for a 1.5 s hold. Writing itself stays with the caller (`emit.write`).
 */
export function useParamEdit(
  props: ParamEditProps,
  emit: ParamEditEmit,
  refs: {
    field: Ref<{ focus: () => void } | null>
    writeButton: Ref<{ $el: HTMLElement } | null>
  },
) {
  const { t } = useI18n()

  const integer = computed(() => props.param.param_type !== 'float')
  const units = computed(() => props.meta?.units ?? null)
  const current = computed(() => valueText(props.param.value, integer.value, props.meta))
  /**
   * The draft was typed or picked in this field. A draft made anywhere else
   * (a frame card, another view of the same parameter) is never written just
   * because focus passed through the field: it always waits for Write or Hold.
   */
  const ownDraft = ref(false)
  const text = computed({
    get: () => props.draft ?? current.value,
    set: (next: string) => {
      ownDraft.value = true
      emit.draft(next === current.value ? null : next)
    },
  })

  const read = computed(() =>
    props.draft === undefined ? null : readParamInput(props.draft, props.param.param_type, props.meta),
  )
  const value = computed(() => (read.value && 'value' in read.value ? read.value.value : null))
  /** Text that names several options: the pilot is still choosing, not wrong. */
  const choosing = computed(() => {
    if (props.draft === undefined || !read.value || !('problem' in read.value)) return 0
    return read.value.problem.kind === 'not_number' ? matchingOptions(props.draft, props.meta).length : 0
  })
  const problem = computed(() => {
    if (!read.value || !('problem' in read.value) || choosing.value > 0) return null
    const p = read.value.problem
    return p.kind === 'type_range'
      ? t('params.edit.problem.type_range', { min: p.min, max: p.max })
      : t(`params.edit.problem.${p.kind}`)
  })
  const readOnly = computed(() => props.meta?.read_only ?? false)
  const unchanged = computed(() => value.value !== null && sameValue(value.value, props.param))
  /** A valid, different value waits for Write. */
  const pending = computed(() => value.value !== null && !unchanged.value && !readOnly.value)
  const warnings = computed(() => {
    if (value.value === null) return []
    const w = metaWarnings(value.value, props.meta)
    return [
      w.outOfRange ? t('params.edit.warn.outOfRange', { min: props.meta?.min, max: props.meta?.max }) : null,
      w.notAnOption ? t('params.edit.warn.notAnOption') : null,
      w.unknownBits ? t('params.edit.warn.unknownBits') : null,
    ].filter((w): w is string => w !== null)
  })

  /**
   * Written without a button: disarmed, nothing to warn about, not a draft
   * that just failed, and typed or picked in this field.
   */
  const auto = computed(() => !props.armed && warnings.value.length === 0 && !props.failed && ownDraft.value)
  /** The pilot is in the field now. */
  const editing = ref(false)
  watch(
    () => props.draft,
    (draft) => {
      if (draft === undefined) ownDraft.value = false
    },
  )
  /** Enter started the write: give the field focus back when it ends. */
  let refocus = false
  // The field is disabled while its write runs, and a disabled input does not
  // always report losing focus; without this a failed write could leave
  // `editing` true and hide the Write button.
  watch(
    () => props.writing,
    async (now) => {
      if (now) {
        editing.value = false
        return
      }
      if (refocus) {
        refocus = false
        await nextTick()
        refs.field.value?.focus()
      }
    },
  )
  /**
   * The draft needs Write or Hold: armed, warned, or it cannot be sent right
   * now. A draft left behind unwritten (the vehicle was armed or busy when the
   * pilot moved on, or it was set from outside the field) gets one too, so it
   * can still be sent.
   */
  const needsButton = computed(
    () => pending.value && (!auto.value || props.locked || (!editing.value && !props.writing)),
  )

  /** A value as the pilot reads it: the option's name and the number, or the number with its unit. */
  const describe = (v: number | null) => {
    const label = props.meta?.bits.length ? undefined : props.meta?.options.find((o) => o.value === v)?.label
    const shown = formatWithUnit(v, integer.value, units.value)
    return label ? `${label} (${shown})` : shown
  }

  function write(held = false) {
    if (value.value !== null && pending.value && !props.locked && !props.writing)
      emit.write(value.value, held)
  }

  /**
   * The pilot is done with the draft. Disarmed and unwarned: write it.
   * Otherwise Enter moves to Write or Hold, so sending stays a second,
   * deliberate action.
   */
  async function finish(how: 'enter' | 'pick' | 'leave') {
    // A picked option reaches `draft` through the parent first.
    await nextTick()
    if (!pending.value || props.writing) return
    if (auto.value && !props.locked) {
      // Leaving moved focus on to where the pilot went; Enter stays here.
      refocus = how === 'enter'
      write()
      return
    }
    if (how === 'enter') {
      await nextTick()
      refs.writeButton.value?.$el.focus()
    }
  }

  function cancel() {
    emit.draft(null)
    refs.field.value?.focus()
  }

  return {
    integer,
    units,
    text,
    value,
    choosing,
    problem,
    readOnly,
    pending,
    warnings,
    editing,
    needsButton,
    describe,
    finish,
    cancel,
    write,
  }
}
