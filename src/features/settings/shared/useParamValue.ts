import { computed, toValue, type MaybeRefOrGetter } from 'vue'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import { listedOptions, readParamInput } from '../parameters/paramView'
import { resolveParam } from './paramAliases'

/**
 * One parameter's value for a page that reacts to it (a frame picture, a card
 * shown only for one choice). `shown` is the draft when the pilot has typed a
 * valid one, else the vehicle's value, so the page follows the edit before it
 * is written. `pick` only makes a draft: writing stays with the parameter's
 * own field (`ParamField`), under the same rules as everywhere else.
 */
export function useParamValue(name: MaybeRefOrGetter<string>) {
  const params = useParamsStore()
  const metaStore = useParamMetaStore()

  const param = computed(() => {
    const list = params.current?.params ?? []
    const resolved = resolveParam(toValue(name), (n) => list.some((p) => p.name === n))
    return resolved ? (list.find((p) => p.name === resolved) ?? null) : null
  })
  const meta = computed(() => (param.value ? metaStore.of(param.value.name) : undefined))
  /** The vehicle's value; `null` when unknown or the vehicle has no such parameter. */
  const current = computed(() => param.value?.value ?? null)
  const draft = computed(() => {
    const p = param.value
    const text = p ? params.drafts.get(p.name) : undefined
    if (!p || text === undefined) return null
    const read = readParamInput(text, p.param_type, meta.value)
    return 'value' in read ? read.value : null
  })
  const shown = computed(() => draft.value ?? current.value)
  const options = computed(() => listedOptions(meta.value))

  /** Makes `value` the draft (or drops the draft when it is the vehicle's value). */
  function pick(value: number) {
    const p = param.value
    if (!p) return
    if (value === p.value) {
      params.setDraft(p.name, null)
      return
    }
    const label = options.value.find((o) => o.value === value)?.label
    params.setDraft(p.name, label ? `${value}: ${label}` : String(value))
  }

  return { param, meta, current, draft, shown, options, pick }
}
