<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useToastStore } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import ParamFieldRow from './ParamFieldRow.vue'
import { sameValue } from '../parameters/paramView'
import { resolveParam } from './paramAliases'

/** A second parameter that the same edit writes. */
export interface ParamTwin {
  name: string
  /** Said beside the change before it is written, e.g. "also pitch". */
  label: string
}

/**
 * One parameter as a row of a settings card, written the same way as in the
 * Parameters table (ADR 0007); no page writes parameters by itself. A renamed
 * parameter is found by any of its names (`paramAliases`); a parameter the
 * vehicle does not have is not shown.
 */
const props = defineProps<{
  /** The parameter's newest name; older names are tried too. */
  name: string
  /** What a value does, in one line (a failsafe action, "0 turns it off"); for the draft or the current value. */
  explain?: (value: number) => string | null
  /** `warn` for an effect that is a caution (a switch that stops the motors). */
  explainTone?: 'muted' | 'warn'
  /** A label for this page in place of the metadata's name (e.g. "Position 3"). */
  label?: string
  /** A line in place of the metadata's description, e.g. the PWM band of a switch position. */
  hint?: string
  /** Marks the row, e.g. the flight mode the switch selects now. */
  active?: boolean
  /** What that mark means, read out by screen readers ("The switch is in this position"). */
  activeLabel?: string
  /**
   * Gives the parameter that takes the same value after this one is written
   * (Lock Roll/Pitch, ADR 0013); `null` for none.
   */
  twin?: (name: string) => ParamTwin | null
}>()
const { t } = useI18n()
const toasts = useToastStore()
const params = useParamsStore()
const metaStore = useParamMetaStore()

const byName = computed(() => new Map((params.current?.params ?? []).map((p) => [p.name, p])))
const param = computed(() => {
  const name = resolveParam(props.name, (n) => byName.value.has(n))
  return name ? (byName.value.get(name) ?? null) : null
})
/** The parameter the same edit also writes, if the vehicle has it. */
const twin = computed(() => {
  const other = param.value && props.twin?.(param.value.name)
  return other && byName.value.has(other.name) ? other : null
})
const armed = computed(() => params.vehicle?.armed ?? false)
/** No write without a live vehicle, during a download or a reviewed batch, or while another parameter is written. */
const locked = computed(
  () =>
    !params.vehicle ||
    params.vehicle.stale ||
    params.busy ||
    params.writeLock ||
    (params.writing !== null && params.writing !== param.value?.name),
)

function setDraft(text: string | null) {
  if (param.value) params.setDraft(param.value.name, text)
}
async function write(value: number, held: boolean) {
  const name = param.value?.name
  const before = params.vehicle
  if (!name || !before) return
  const second = twin.value?.name
  if ((await params.write(name, value, { held })) !== null || !second) return
  // One confirmed edit covers both, but only on the vehicle it was made for,
  // and never on one that was armed in between without a hold.
  const now = params.vehicle
  const other = now?.system_id === before.system_id ? byName.value.get(second) : undefined
  if (other && sameValue(value, other)) return
  const allowed = !!other && !!now && !now.stale && (!now.armed || held)
  const error = allowed
    ? await params.write(second, value, { systemId: before.system_id, held })
    : ({ kind: 'no_vehicle' } as const)
  if (error === null) return
  toasts.push({
    tone: 'bad',
    title: t('fc.tune.lock.half'),
    description: t('fc.tune.lock.halfHint', { written: name, name: second }),
  })
}
</script>

<template>
  <ParamFieldRow
    v-if="param"
    :param="param"
    :meta="metaStore.of(param.name)"
    :draft="params.drafts.get(param.name)"
    :failed="params.failed.has(param.name)"
    :armed="armed"
    :writing="params.writing === param.name"
    :locked="locked"
    :explain="explain"
    :explain-tone="explainTone"
    :label="label"
    :hint="hint"
    :active="active"
    :active-label="activeLabel"
    :also="twin?.label"
    @draft="setDraft"
    @write="write"
  />
</template>
