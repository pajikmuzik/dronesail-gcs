<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleDashed, Flag, Grid3x3, MapPin, Pentagon, Trash2, Undo2 } from '@lucide/vue'
import { AppButton, IconButton, NumberField, PanelCard, SelectField, StateView } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { usePlanStore, type PlanTool } from '@/stores/plan'
import { MAX_SURVEY_LINES } from './survey'
import { commandsFor } from './missionCommands'
import { fenceShapes } from './planModel'
import { useItemText } from './itemText'
import MissionItemEditor from './MissionItemEditor.vue'
import PointList from './PointList.vue'
import type { LatLon } from './geo'

/**
 * Plan, right column: what a map click does (tools of the active list), the
 * survey generator while it is open, and the editor of the selected item.
 */
const { t } = useI18n()
const plan = usePlanStore()
const units = useUnits()
const { commandName } = useItemText()

interface ToolDef {
  tool: PlanTool
  label: string
  icon: typeof MapPin
}

const tools = computed<ToolDef[]>(() => {
  switch (plan.activeList) {
    case 'mission':
      return [
        { tool: 'point', label: t('plan.tools.waypoint'), icon: MapPin },
        { tool: 'survey', label: t('plan.tools.survey'), icon: Grid3x3 },
      ]
    case 'fence':
      return [
        { tool: 'polygon_in', label: t('plan.tools.polygonIn'), icon: Pentagon },
        { tool: 'polygon_out', label: t('plan.tools.polygonOut'), icon: Pentagon },
        { tool: 'circle_in', label: t('plan.tools.circleIn'), icon: CircleDashed },
        { tool: 'circle_out', label: t('plan.tools.circleOut'), icon: CircleDashed },
        { tool: 'return', label: t('plan.tools.returnPoint'), icon: Flag },
      ]
    default:
      return [{ tool: 'point', label: t('plan.tools.rallyPoint'), icon: Flag }]
  }
})

/** In Fence, "point" means no drawing tool: a click selects. */
const toolHint = computed(() => {
  switch (plan.tool) {
    case 'point':
      return plan.activeList === 'fence' ? t('plan.hint.fence') : t(`plan.hint.${plan.activeList}`)
    case 'polygon_in':
    case 'polygon_out':
      return t('plan.hint.polygon', { count: plan.draft.length })
    case 'survey':
      return t('plan.hint.survey', { count: plan.draft.length })
    default:
      return t('plan.hint.placeOnce')
  }
})

function pick(tool: PlanTool) {
  plan.setTool(plan.tool === tool ? 'point' : tool)
}

const drawingPolygon = computed(() => plan.tool === 'polygon_in' || plan.tool === 'polygon_out')
/** A polygon or survey area is being drawn. */
const drawing = computed(() => drawingPolygon.value || plan.tool === 'survey')
const draftSelected = ref<number | null>(null)
watch(
  () => plan.tool,
  () => (draftSelected.value = null),
)
function removeDraft(index: number) {
  plan.removeDraftPoint(index)
  draftSelected.value = null
}

// ---- the selected fence polygon's vertices --------------------------------
const polygon = computed(() => (selectedShape.value?.kind === 'polygon' ? selectedShape.value : null))
const vertexPoints = computed(
  () => polygon.value?.items.map((v) => ({ lat: v.lat_deg, lon: v.lon_deg })) ?? [],
)
const selectedVertex = computed(() => {
  const i = polygon.value?.items.findIndex((v) => v.uid === plan.selected) ?? -1
  return i >= 0 ? i : null
})
const vertexUid = (index: number) => polygon.value?.items[index]?.uid
function selectVertex(index: number) {
  const uid = vertexUid(index)
  if (uid !== undefined) plan.select(uid)
}
function moveVertex(index: number, at: LatLon) {
  const uid = vertexUid(index)
  if (uid !== undefined) plan.update(uid, { lat_deg: at.lat, lon_deg: at.lon }, 'fence')
}
function removeVertex(index: number) {
  const items = polygon.value?.items
  const uid = vertexUid(index)
  if (!items || uid === undefined) return
  // Keep the shape selected: pick a neighbouring vertex.
  const neighbour = items[index === 0 ? 1 : index - 1]?.uid ?? null
  plan.removeFence(uid)
  plan.select(neighbour)
}
function insertVertex(index: number) {
  const uid = vertexUid(index)
  if (uid !== undefined) plan.insertFenceVertex(uid)
}

// ---- insert a command without a position ---------------------------------
// Re-mounted after each pick so it shows its placeholder again.
const insertKey = ref(0)
const insertOptions = computed(() =>
  commandsFor(plan.family)
    .filter((c) => c.placement !== 'point')
    .map((c) => ({ value: String(c.id), label: commandName(c.id) })),
)
function insert(value: string | undefined) {
  if (value === undefined) return
  plan.insertCommand(Number(value))
  insertKey.value++
}

// ---- survey ------------------------------------------------------------
const surveyLines = computed(() => {
  const n = Math.floor(plan.surveyPreview.length / 2)
  return n > 0 ? n : null
})
const surveyLengthText = computed(() => {
  const d = units.distance(plan.surveyPreview.length > 1 ? plan.surveyLengthM : null)
  return d.value === null ? d.text : `${d.text} ${d.unit}`
})
const surveyWarning = computed(() =>
  surveyLines.value === null && plan.draft.length >= 3
    ? t('plan.survey.tooDense', { max: MAX_SURVEY_LINES })
    : null,
)
const surveyField = (key: 'spacingM' | 'overshootM' | 'altitudeM') =>
  computed({
    get: () => units.altitudeFromMetres(plan.survey[key]),
    set: (v: number | null) => {
      if (v !== null && v >= 0) plan.survey[key] = units.altitudeToMetres(v)
    },
  })
const spacing = surveyField('spacingM')
const overshoot = surveyField('overshootM')
const surveyAlt = surveyField('altitudeM')
const angle = computed({
  get: () => plan.survey.angleDeg,
  set: (v: number | null) => {
    if (v !== null) plan.survey.angleDeg = ((v % 180) + 180) % 180
  },
})

// ---- the selected fence shape / rally point --------------------------
const selectedShape = computed(() => {
  if (plan.activeList !== 'fence' || plan.selected === null) return null
  return (
    fenceShapes(plan.doc.fence).find((s) =>
      s.kind === 'polygon' ? s.items.some((v) => v.uid === plan.selected) : s.item.uid === plan.selected,
    ) ?? null
  )
})
const circleRadius = computed({
  get: () => {
    const s = selectedShape.value
    return s?.kind === 'circle' ? units.altitudeFromMetres(s.item.param1 ?? 0) : null
  },
  set: (v: number | null) => {
    const s = selectedShape.value
    if (s?.kind === 'circle' && v !== null && v > 0)
      plan.update(s.item.uid, { param1: units.altitudeToMetres(v) }, 'fence')
  },
})
const pointAltitude = computed({
  get: () => (plan.selectedItem ? units.altitudeFromMetres(plan.selectedItem.alt_m) : null),
  set: (v: number | null) => {
    if (plan.selectedItem && v !== null)
      plan.update(plan.selectedItem.uid, { alt_m: units.altitudeToMetres(v) })
  },
})
const shapeTitle = computed(() => {
  const s = selectedShape.value
  if (!s) return ''
  if (s.kind === 'polygon') return t(s.inclusion ? 'plan.fence.keepInPolygon' : 'plan.fence.keepOutPolygon')
  if (s.kind === 'circle') return t(s.inclusion ? 'plan.fence.keepInCircle' : 'plan.fence.keepOutCircle')
  return t('plan.commands.fenceReturn')
})
</script>

<template>
  <PanelCard class="above-dock scroll-y h-full pr-0.5" data-testid="plan-tools">
    <!-- Tools: what a click on the map does. Fixed-height hint below. -->
    <div class="flex flex-wrap gap-1" role="toolbar" :aria-label="t('plan.tools.label')">
      <IconButton
        v-for="def in tools"
        :key="def.tool"
        :label="def.label"
        variant="secondary"
        :pressed="plan.tool === def.tool"
        :class="{
          'text-ok!': def.tool === 'polygon_in' || def.tool === 'circle_in',
          'text-bad!': def.tool === 'polygon_out' || def.tool === 'circle_out',
        }"
        :data-tool="def.tool"
        @click="pick(def.tool)"
      >
        <component :is="def.icon" class="size-5" aria-hidden="true" />
      </IconButton>
      <SelectField
        v-if="plan.activeList === 'mission' && plan.tool === 'point'"
        :key="insertKey"
        :model-value="undefined"
        :label="t('plan.insertCommand')"
        hide-label
        :placeholder="t('plan.insertCommand')"
        :options="insertOptions"
        class="min-w-0 flex-1"
        data-testid="insert-command"
        @update:model-value="insert"
      />
    </div>
    <p
      class="m-0 line-clamp-2 h-9 shrink-0 px-1 text-caption leading-tight text-fg-muted"
      data-testid="tool-hint"
    >
      {{ toolHint }}
    </p>

    <!-- Drawing a fence polygon -->
    <div v-if="drawingPolygon" class="grid grid-cols-[auto_1fr_1fr] gap-2">
      <IconButton
        :label="t('plan.undoPoint')"
        :disabled="plan.draft.length === 0"
        @click="plan.undoDraftPoint()"
      >
        <Undo2 class="size-4" aria-hidden="true" />
      </IconButton>
      <AppButton variant="secondary" @click="plan.setTool('point')">{{ t('common.cancel') }}</AppButton>
      <AppButton :disabled="plan.draft.length < 3" data-testid="finish-polygon" @click="plan.finishPolygon()">
        {{ t('plan.finishPolygon') }}
      </AppButton>
    </div>

    <!-- Survey generator -->
    <template v-else-if="plan.tool === 'survey'">
      <div class="grid grid-cols-2 gap-2" data-testid="survey-form">
        <NumberField
          v-model="spacing"
          :label="t('plan.survey.spacing')"
          :unit="units.altitude(0).unit"
          :min="1"
        />
        <NumberField v-model="angle" :label="t('plan.survey.angle')" :unit="t('units.deg')" :step="5" />
        <NumberField
          v-model="overshoot"
          :label="t('plan.survey.overshoot')"
          :unit="units.altitude(0).unit"
          :min="0"
        />
        <NumberField v-model="surveyAlt" :label="t('plan.params.altitude')" :unit="units.altitude(0).unit" />
      </div>
      <dl class="m-0 grid grid-cols-2 gap-x-2 px-1 text-caption">
        <dt class="text-fg-muted">{{ t('plan.survey.lines') }}</dt>
        <dd class="m-0 text-right tabular-nums">{{ surveyLines ?? '—' }}</dd>
        <dt class="text-fg-muted">{{ t('plan.survey.length') }}</dt>
        <dd class="m-0 text-right tabular-nums">
          {{ surveyLengthText }}
        </dd>
      </dl>
      <!-- Always one line high, so the buttons below don't move. -->
      <p class="m-0 h-4 truncate px-1 text-caption leading-4 text-warn" role="status">
        {{ surveyWarning }}
      </p>
      <div class="grid grid-cols-[auto_1fr_1fr] gap-2">
        <IconButton
          :label="t('plan.undoPoint')"
          :disabled="plan.draft.length === 0"
          @click="plan.undoDraftPoint()"
        >
          <Undo2 class="size-4" aria-hidden="true" />
        </IconButton>
        <AppButton variant="secondary" @click="plan.setTool('point')">{{ t('common.cancel') }}</AppButton>
        <AppButton :disabled="surveyLines === null" data-testid="add-survey" @click="plan.addSurvey()">
          {{ t('plan.survey.add') }}
        </AppButton>
      </div>
    </template>

    <div class="min-h-0 flex-1 border-t border-line pt-3">
      <!-- Points of the shape being drawn: also pins on the map, drag them there. -->
      <PointList
        v-if="drawing"
        :points="plan.draft"
        :selected="draftSelected"
        data-testid="draft-points"
        @select="(i) => (draftSelected = i)"
        @move="(i, at) => plan.moveDraftPoint(i, at)"
        @remove="removeDraft"
      />
      <!-- Mission item -->
      <MissionItemEditor
        v-else-if="plan.activeList === 'mission' && plan.selectedItem"
        :key="plan.selectedItem.uid"
        :item="plan.selectedItem"
      />

      <!-- Fence shape -->
      <div v-else-if="selectedShape" class="flex flex-col gap-3" data-testid="fence-editor">
        <div class="-my-2 flex items-center gap-1">
          <h3 class="m-0 min-w-0 flex-1 px-1 text-label font-semibold text-fg-muted">{{ shapeTitle }}</h3>
          <IconButton
            :label="t('plan.fence.deleteShape')"
            data-testid="fence-delete"
            @click="plan.selected !== null && plan.removeFence(plan.selected, true)"
          >
            <Trash2 class="size-4" aria-hidden="true" />
          </IconButton>
        </div>
        <template v-if="selectedShape.kind === 'polygon'">
          <p class="m-0 px-1 text-caption text-fg-muted">{{ t('plan.fence.polygonNote') }}</p>
          <PointList
            :points="vertexPoints"
            :selected="selectedVertex"
            :min-points="3"
            can-insert
            data-testid="fence-points"
            @select="selectVertex"
            @move="moveVertex"
            @remove="removeVertex"
            @insert="insertVertex"
          />
        </template>
        <NumberField
          v-if="selectedShape.kind === 'circle'"
          v-model="circleRadius"
          :label="t('plan.params.radius')"
          :unit="units.altitude(0).unit"
          :min="1"
        />
        <p v-if="selectedShape.kind === 'return'" class="m-0 px-1 text-caption text-fg-muted">
          {{ t('plan.fence.returnNote') }}
        </p>
      </div>

      <!-- Rally point -->
      <div
        v-else-if="plan.activeList === 'rally' && plan.selectedItem"
        class="flex flex-col gap-3"
        data-testid="rally-editor"
      >
        <div class="-my-2 flex items-center gap-1">
          <h3 class="m-0 min-w-0 flex-1 px-1 text-label font-semibold text-fg-muted">
            {{ t('plan.commands.rallyPoint') }}
          </h3>
          <IconButton :label="t('plan.editor.delete')" @click="plan.remove(plan.selectedItem.uid)">
            <Trash2 class="size-4" aria-hidden="true" />
          </IconButton>
        </div>
        <NumberField
          v-model="pointAltitude"
          :label="t('plan.params.altitude')"
          :unit="units.altitude(0).unit"
        />
        <p class="m-0 px-1 text-caption text-fg-muted">{{ t('plan.rallyNote') }}</p>
      </div>

      <StateView v-else :title="t('plan.editor.noneTitle')" :description="t('plan.editor.noneDescription')" />
    </div>
  </PanelCard>
</template>
