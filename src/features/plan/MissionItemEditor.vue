<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, ChevronUp, Trash2 } from '@lucide/vue'
import { IconButton, NumberField, SelectField } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import type { MissionFrame, MissionItem } from '@/services/gcsApi'
import { usePlanStore } from '@/stores/plan'
import { commandDef, commandsFor, paramsFor, type ParamSpec } from './missionCommands'
import { useItemText } from './itemText'
import type { PlanItem } from './planModel'

/**
 * Edits one mission item: its command, altitude and reference, the params
 * this vehicle type reads, and its position. Home (item 0) only has a place
 * and an altitude above sea level: ArduPilot uses its own home.
 */
const props = defineProps<{ item: PlanItem }>()
const { t, te } = useI18n()
const plan = usePlanStore()
const units = useUnits()
const { commandName } = useItemText()

const seq = computed(() => plan.doc.mission.findIndex((i) => i.uid === props.item.uid))
const isHome = computed(() => seq.value === 0)
const def = computed(() => commandDef(props.item.command))
const placement = computed(() => (isHome.value ? 'point' : (def.value?.placement ?? 'point')))
const params = computed(() => (def.value ? paramsFor(def.value, plan.family) : []))

const commandOptions = computed(() => {
  // SelectField takes string values.
  const options = commandsFor(plan.family).map((c) => ({ value: String(c.id), label: commandName(c.id) }))
  if (!options.some((o) => o.value === String(props.item.command))) {
    options.unshift({ value: String(props.item.command), label: commandName(props.item.command) })
  }
  return options
})
const frameOptions = computed(() =>
  (['relative', 'amsl', 'terrain'] as MissionFrame[]).map((value) => ({
    value,
    label: t(`plan.frames.${value}`),
  })),
)

function patch(p: Partial<MissionItem>) {
  plan.update(props.item.uid, p, 'mission')
}

const command = computed({
  get: () => String(props.item.command),
  set: (id: string | undefined) => {
    const next = Number(id)
    if (id !== undefined && next !== props.item.command) plan.setCommand(props.item.uid, next)
  },
})

const altitude = computed({
  get: () => units.altitudeFromMetres(props.item.alt_m),
  set: (v: number | null) => {
    if (v !== null) patch({ alt_m: units.altitudeToMetres(v) })
  },
})
const frame = computed({
  get: () => props.item.frame,
  set: (f: MissionFrame | undefined) => {
    if (f) patch({ frame: f })
  },
})
const lat = computed({
  get: () => props.item.lat_deg,
  set: (v: number | null) => {
    if (v !== null && Math.abs(v) <= 90) patch({ lat_deg: v })
  },
})
const lon = computed({
  get: () => props.item.lon_deg,
  set: (v: number | null) => {
    if (v !== null && Math.abs(v) <= 180) patch({ lon_deg: v })
  },
})

type ParamKey = 'param1' | 'param2' | 'param3' | 'param4'
/** DO_CHANGE_SPEED: −1 keeps the current speed or throttle. */
const NO_CHANGE = -1
const keyOf = (spec: ParamSpec): ParamKey => `param${spec.param}`

/** Display value of a param (distances and speeds follow the unit setting). */
function shown(spec: ParamSpec): number | null {
  const v = props.item[keyOf(spec)]
  if (v === null) return null
  if (spec.unit === 'distance') return units.altitudeFromMetres(v)
  // −1 is ArduPilot's "no change", never a converted speed.
  if (spec.unit === 'speed') return v === NO_CHANGE ? v : units.speedFromMps(v)
  return v
}

function setParam(spec: ParamSpec, v: number | null | undefined) {
  let value = v ?? null
  if (value !== null && spec.unit === 'distance') value = units.altitudeToMetres(value)
  if (value !== null && spec.unit === 'speed' && value !== NO_CHANGE) value = units.speedToMps(value)
  patch({ [keyOf(spec)]: value })
}

function unitLabel(spec: ParamSpec): string | undefined {
  switch (spec.unit) {
    case 'distance':
      return units.altitude(0).unit
    case 'speed':
      return units.speed(0).unit
    case 'time':
      return t('units.s')
    case 'angle':
      return t('units.deg')
    case 'percent':
      return '%'
    case 'pwm':
      return t('units.us')
    default:
      return undefined
  }
}

const choiceOptions = (spec: ParamSpec) =>
  (spec.choices ?? []).map((c) => ({ value: String(c.value), label: t(`plan.choices.${c.key}`) }))

function choiceValue(spec: ParamSpec): string | undefined {
  const v = props.item[keyOf(spec)]
  return v === null ? undefined : String(v)
}
</script>

<template>
  <div class="flex min-h-0 flex-col gap-3" data-testid="item-editor">
    <div class="-my-2 flex items-center gap-1">
      <h3 class="m-0 min-w-0 flex-1 px-1 text-label font-semibold text-fg-muted">
        {{ isHome ? t('plan.commands.home') : t('plan.editor.item', { seq }) }}
      </h3>
      <template v-if="!isHome">
        <IconButton :label="t('plan.editor.moveUp')" :disabled="seq <= 1" @click="plan.moveBy(item.uid, -1)">
          <ChevronUp class="size-4" aria-hidden="true" />
        </IconButton>
        <IconButton
          :label="t('plan.editor.moveDown')"
          :disabled="seq >= plan.doc.mission.length - 1"
          @click="plan.moveBy(item.uid, 1)"
        >
          <ChevronDown class="size-4" aria-hidden="true" />
        </IconButton>
      </template>
      <IconButton
        :label="t('plan.editor.delete')"
        :disabled="isHome && plan.doc.mission.length > 1"
        data-testid="item-delete"
        @click="plan.remove(item.uid, 'mission')"
      >
        <Trash2 class="size-4" aria-hidden="true" />
      </IconButton>
    </div>

    <p v-if="isHome" class="m-0 text-caption text-fg-muted">{{ t('plan.editor.homeNote') }}</p>
    <SelectField
      v-else
      v-model="command"
      :label="t('plan.editor.command')"
      :options="commandOptions"
      data-testid="item-command"
    />

    <div v-if="placement !== 'none'" class="grid grid-cols-2 gap-2">
      <NumberField
        v-model="altitude"
        :label="t('plan.params.altitude')"
        :unit="units.altitude(0).unit"
        :step="1"
        data-testid="item-altitude"
      />
      <SelectField
        v-if="!isHome"
        v-model="frame"
        :label="t('plan.params.frame')"
        :options="frameOptions"
        data-testid="item-frame"
      />
      <div v-else class="self-end pb-3 text-caption text-fg-muted">{{ t('plan.frames.amsl') }}</div>
    </div>

    <div v-if="params.length > 0" class="grid grid-cols-2 gap-2">
      <template v-for="spec in params" :key="spec.param">
        <SelectField
          v-if="spec.unit === 'choice'"
          :model-value="choiceValue(spec)"
          :label="t(`plan.params.${spec.key}`)"
          :options="choiceOptions(spec)"
          @update:model-value="(v) => setParam(spec, v === undefined ? null : Number(v))"
        />
        <NumberField
          v-else
          :model-value="shown(spec)"
          :label="t(`plan.params.${spec.key}`)"
          :unit="unitLabel(spec)"
          :min="spec.unit === 'distance' || spec.unit === 'speed' ? undefined : spec.min"
          :max="spec.unit === 'distance' || spec.unit === 'speed' ? undefined : spec.max"
          :step="spec.step ?? 1"
          :hint="te(`plan.paramHints.${spec.key}`) ? t(`plan.paramHints.${spec.key}`) : undefined"
          :data-param="spec.param"
          @update:model-value="(v) => setParam(spec, v)"
        />
      </template>
    </div>

    <!-- One per row: coordinates need room for 7 decimals. -->
    <div v-if="placement === 'point'" class="grid grid-cols-1 gap-2">
      <NumberField v-model="lat" :label="t('plan.params.latitude')" :step="0.00001" :min="-90" :max="90" />
      <NumberField v-model="lon" :label="t('plan.params.longitude')" :step="0.00001" :min="-180" :max="180" />
    </div>
  </div>
</template>
