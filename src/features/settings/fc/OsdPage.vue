<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Monitor, MonitorOff, RefreshCw } from '@lucide/vue'
import { AppButton, NumberField, SegmentedControl, StateView, SwitchField } from '@/ui'
import type { OsdMenuLine } from '@/services/osdApi'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import OsdCanvas from './OsdCanvas.vue'
import OsdChangeBar from './OsdChangeBar.vue'
import OsdItemList, { type OsdListGroup } from './OsdItemList.vue'
import OsdMenuLineEditor from './OsdMenuLineEditor.vue'
import { menuTextOf } from './osdMenuLine'
import {
  displaysOf,
  gridsFor,
  groupOfItem,
  isKnownItem,
  isMenuScreen,
  MENU_GRID,
  menuElements,
  OSD_GROUPS,
  OSD_TYPE,
  problemsOf,
  SAVE_ID,
  screenItems,
  type OsdGrid,
  type OsdProblem,
  type OsdStyle,
  type Place,
} from './osdLayout'
import { useOsdChanges } from './useOsdChanges'
import { useOsdMenu } from './useOsdMenu'

/**
 * Flight Controller › OSD (ADR 0014): the displays, six screens with a drag
 * canvas, then switching, look and warnings. A move is written when the item
 * is let go; on an armed vehicle it waits for a hold.
 */
const { t } = useI18n()
const params = useParamsStore()
const metaStore = useParamMetaStore()
const changes = useOsdChanges()
const { values, locked, waiting, writing, saved, undoable } = changes

const armed = computed(() => params.vehicle?.armed ?? false)
const value = (name: string) => values.value.get(name) ?? null
const has = (name: string) => values.value.has(name)

// ---- displays --------------------------------------------------------------------------

const hasOsd = computed(() => has('OSD_TYPE'))
const isOff = computed(() => value('OSD_TYPE') === OSD_TYPE.none)
const displays = computed(() => displaysOf(value('OSD_TYPE'), value('OSD_TYPE2')))
const style = computed<OsdStyle>(() => ({
  units: value('OSD_UNITS') ?? 0,
  // Bit 0, `OPTION_DECIMAL_PACK`.
  decimalPack: ((value('OSD_OPTIONS') ?? 0) & 1) !== 0,
  sidebarOffset: value('OSD_SB_H_OFS') ?? 0,
  sidebarExtend: value('OSD_SB_V_EXT') ?? 0,
}))

// ---- the open screen ---------------------------------------------------------------------

const SCREENS = ['1', '2', '3', '4', '5', '6'] as const
type ScreenId = (typeof SCREENS)[number]
const screenId = ref<ScreenId>('1')
const screen = computed(() => Number(screenId.value))
const isMenu = computed(() => isMenuScreen(screen.value))
const enableName = (n: number | string) => `OSD${n}_ENABLE`
const isOn = (n: number | string) => (value(enableName(n)) ?? 0) !== 0
const screens = computed(() =>
  SCREENS.map((id) => ({
    value: id,
    label: t('fc.osd.screen.name', { n: id }),
    icon: isOn(id) ? Monitor : MonitorOff,
    disabled: !has(enableName(id)),
  })),
)

const grids = computed(() =>
  isMenu.value ? [MENU_GRID] : gridsFor(displays.value, value(`OSD${screen.value}_TXT_RES`)),
)
const gridId = ref<OsdGrid['id']>('pal')
const grid = computed(() => grids.value.find((g) => g.id === gridId.value) ?? grids.value[0]!)
const gridOptions = computed(() =>
  grids.value.map((g) => ({ value: g.id, label: t(`fc.osd.grid.${g.id}`, { cols: g.cols, rows: g.rows }) })),
)
/** Cells are 12 × 18, so the tallest grid gives the box. */
const ratio = computed(() => Math.min(...grids.value.map((g) => (g.cols * 12) / (g.rows * 18))))

const menu = useOsdMenu(() => (isMenu.value && isOn(screen.value) ? screen.value : null))
const byName = computed(() => new Map((params.current?.params ?? []).map((p) => [p.name, p])))

const elements = computed(() => {
  if (!isOn(screen.value)) return []
  if (!isMenu.value) return screenItems(screen.value, values.value, displays.value, style.value)
  const texts = (menu.lines.value ?? []).map((line) =>
    menuTextOf(
      line,
      line ? byName.value.get(line.param) : undefined,
      line ? metaStore.of(line.param) : undefined,
    ),
  )
  return menuElements(screen.value, values.value, texts)
})
const problems = computed(() => problemsOf(elements.value, grid.value))

function labelOf(id: string): string {
  if (!isMenu.value) return isKnownItem(id) ? t(`fc.osd.item.${id}`) : id
  if (id === SAVE_ID) return t('fc.osd.menu.save')
  const line = menu.lines.value?.[Number(id) - 1]
  return t('fc.osd.menu.line', { line: id, name: line?.param ?? t('fc.osd.menu.empty') })
}
function problemText(problem: OsdProblem | undefined): string | null {
  if (!problem) return null
  if (problem.kind === 'overlap')
    return t('fc.osd.problem.overlap', { names: problem.ids.map(labelOf).join(', ') })
  // A menu line cut short means its name reaches the value's column.
  if (problem.kind === 'cut' && isMenu.value) return t('fc.osd.problem.menuCut')
  return t(`fc.osd.problem.${problem.kind}`)
}

const groups = computed<OsdListGroup[]>(() => {
  const rows = elements.value.map((e) => ({
    id: e.id,
    label: labelOf(e.id),
    canSwitch: e.enName !== null,
    on: e.on,
    x: e.x,
    y: e.y,
    problem: problemText(problems.value.get(e.id)),
  }))
  if (isMenu.value) return [{ id: 'menu', label: t('fc.osd.menu.lines'), rows }]
  return OSD_GROUPS.map((id) => ({
    id,
    label: t(`fc.osd.group.${id}`),
    rows: rows.filter((r) => groupOfItem(r.id) === id).sort((a, b) => a.label.localeCompare(b.label)),
  })).filter((g) => g.rows.length > 0)
})

// ---- selecting and moving ------------------------------------------------------------------

const selectedId = ref<string | null>(null)
const selected = computed(() => elements.value.find((e) => e.id === selectedId.value) ?? null)
watch(screenId, () => {
  changes.leave()
  selectedId.value = null
})

const placeOf = (id: string, to: Place) => {
  const e = elements.value.find((one) => one.id === id)
  return new Map(e ? [[e.xName, to.x] as const, [e.yName, to.y] as const] : [])
}
const stepTo = (to: Partial<Place>) => {
  const e = selected.value
  if (e) changes.step(placeOf(e.id, { x: to.x ?? e.x, y: to.y ?? e.y }))
}
/** The most a position parameter takes; without metadata, the last cell. */
const maxOf = (name: string, last: number) => metaStore.of(name)?.max ?? last
function toggle(id: string, on: boolean) {
  const e = elements.value.find((one) => one.id === id)
  if (!e?.enName) return
  if (on) selectedId.value = id
  changes.commit(new Map([[e.enName, on ? 1 : 0]]))
}
/** Undo may put back a change of another screen: the pilot sees it happen. */
function undo() {
  const n = /^OSD([1-6])_/.exec([...changes.undo().keys()][0] ?? '')?.[1]
  const at = SCREENS.find((id) => id === n)
  if (at) screenId.value = at
}
const toggleScreen = (on: boolean) => changes.commit(new Map([[enableName(screen.value), on ? 1 : 0]]))

const selectedProblem = computed(() =>
  selected.value ? problemText(problems.value.get(selected.value.id)) : null,
)
const menuLine = computed(() => {
  const id = selected.value?.id
  return isMenu.value && id && id !== SAVE_ID ? Number(id) : null
})
const setLine = (to: OsdMenuLine, held: boolean) => {
  if (menuLine.value !== null) void menu.set(menuLine.value, to, held)
}

/** Why there is nothing to edit on this screen. */
const empty = computed(() => {
  if (!isOn(screen.value)) return 'off'
  if (elements.value.length > 0) return null
  return armed.value ? 'afterLanding' : 'reading'
})

// ---- the other settings ----------------------------------------------------------------------

const helpId = useId()
const SWITCHING = ['OSD_SW_METHOD', 'OSD_CHAN', 'OSD_ARM_SCR', 'OSD_DSARM_SCR', 'OSD_FS_SCR', 'OSD_BTN_DELAY']
const LOOK = [
  'OSD_OPTIONS',
  'OSD_MSG_TIME',
  'OSD_CELL_COUNT',
  'OSD_H_OFFSET',
  'OSD_V_OFFSET',
  'OSD_SB_H_OFS',
  'OSD_SB_V_EXT',
  'MSP_OPTIONS',
  'MSP_OSD_NCELLS',
]
const warnings = computed(() => [...byName.value.keys()].filter((name) => name.startsWith('OSD_W_')).sort())
const screenFields = computed(() =>
  ['TXT_RES', 'FONT', 'CHAN_MIN', 'CHAN_MAX', 'ESC_IDX'].map((n) => `OSD${screen.value}_${n}`).filter(has),
)
</script>

<template>
  <ParamsReady>
    <SettingsCard v-if="!hasOsd" data-testid="osd-none">
      <StateView :title="t('fc.osd.none')" :description="t('fc.osd.noneHint')" />
    </SettingsCard>
    <div v-else class="flex flex-col gap-5" data-testid="osd-page">
      <SettingsCard
        :title="t('fc.osd.display.title')"
        :description="t('fc.osd.display.hint')"
        data-testid="osd-display"
      >
        <div class="grid gap-x-10 xl:grid-cols-2">
          <ParamField name="OSD_TYPE" />
          <ParamField name="OSD_TYPE2" />
          <ParamField name="OSD_UNITS" />
          <ParamField name="OSD_FONT" />
        </div>
      </SettingsCard>

      <SettingsCard v-if="isOff" data-testid="osd-off">
        <StateView :title="t('fc.osd.off')" :description="t('fc.osd.offHint')" />
      </SettingsCard>
      <template v-else>
        <WarningNote v-if="displays.msp" :title="t('fc.osd.msp.title')">{{
          t('fc.osd.msp.hint')
        }}</WarningNote>

        <SettingsCard data-testid="osd-editor">
          <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
            <SegmentedControl
              v-model="screenId"
              :options="screens"
              :label="t('fc.osd.screen.pick')"
              data-testid="osd-screens"
            />
            <SwitchField
              :model-value="isOn(screen)"
              :label="t('fc.osd.screen.enable', { n: screen })"
              :inert="locked || !has(enableName(screen))"
              data-testid="osd-screen-enable"
              @update:model-value="toggleScreen"
            />
          </div>

          <OsdChangeBar
            :armed="armed"
            :locked="locked"
            :writing="writing"
            :saved="saved"
            :waiting="waiting.size"
            :can-undo="undoable.size > 0"
            @write="changes.writeWaiting"
            @discard="changes.discard"
            @undo="undo"
          />

          <StateView
            v-if="empty"
            :kind="empty === 'reading' ? 'loading' : 'empty'"
            :title="t(`fc.osd.empty.${empty}`, { n: screen })"
            :description="t(`fc.osd.empty.${empty}Hint`)"
            :data-testid="`osd-empty-${empty}`"
          />
          <div
            v-else
            class="grid items-start gap-5 grid-cols-[14.5rem_minmax(0,1fr)] xl:grid-cols-[17rem_minmax(0,1fr)]"
          >
            <!-- As tall as the canvas column: the list scrolls in it and never sets the height. -->
            <div class="relative h-full min-h-96">
              <div class="absolute inset-0 scroll-y">
                <OsdItemList
                  :groups="groups"
                  :selected="selectedId"
                  :disabled="locked"
                  @select="selectedId = $event"
                  @toggle="toggle"
                />
              </div>
            </div>

            <div class="flex min-w-0 flex-col gap-3">
              <div class="flex h-hit items-center justify-between gap-3">
                <p
                  class="m-0 min-w-0 truncate text-body-sm"
                  :class="problems.size > 0 ? 'font-medium text-warn' : 'text-fg-muted'"
                  data-testid="osd-fit"
                >
                  {{
                    problems.size > 0
                      ? t('fc.osd.problem.count', { count: problems.size })
                      : t('fc.osd.problem.none')
                  }}
                </p>
                <SegmentedControl
                  v-if="gridOptions.length > 1"
                  v-model="gridId"
                  :options="gridOptions"
                  :label="t('fc.osd.grid.pick')"
                  data-testid="osd-grid"
                />
                <span v-else class="text-body-sm text-fg-muted">{{ gridOptions[0]?.label }}</span>
              </div>
              <!-- Tall screens get a large picture, but never one taller than the window. -->
              <div class="mx-auto w-full" :style="{ maxWidth: `calc(max(24rem, 100vh - 20rem) * ${ratio})` }">
                <OsdCanvas
                  :elements="elements"
                  :grid="grid"
                  :ratio="ratio"
                  :selected="selectedId"
                  :problems="problems"
                  :disabled="locked"
                  :label="t('fc.osd.canvas.label', { n: screen })"
                  :describedby="helpId"
                  @select="selectedId = $event"
                  @move="(id, to) => changes.show(placeOf(id, to))"
                  @drop="(id, to) => changes.commit(placeOf(id, to))"
                  @cancel="changes.cancelDrag"
                  @step="(id, to) => changes.step(placeOf(id, to))"
                />
              </div>

              <div
                class="grid min-h-[4.75rem] grid-cols-[minmax(0,1fr)_9rem_9rem] items-end gap-3"
                data-testid="osd-place"
              >
                <div class="flex min-w-0 flex-col gap-0.5 self-center" aria-live="polite">
                  <span class="truncate font-medium">{{
                    selected ? labelOf(selected.id) : t('fc.osd.place.none')
                  }}</span>
                  <span
                    class="line-clamp-2 text-caption"
                    :class="selectedProblem ? 'font-medium text-warn' : 'text-fg-muted'"
                    >{{
                      selectedProblem ?? t(selected ? 'fc.osd.place.fine' : 'fc.osd.place.noneHint')
                    }}</span
                  >
                </div>
                <template v-if="selected">
                  <NumberField
                    :model-value="selected.x"
                    :label="t('fc.osd.place.x')"
                    :min="0"
                    :max="maxOf(selected.xName, grid.cols - 1)"
                    :inert="locked"
                    @update:model-value="$event !== null && stepTo({ x: $event })"
                  />
                  <NumberField
                    :model-value="selected.y"
                    :label="t('fc.osd.place.y')"
                    :min="0"
                    :max="maxOf(selected.yName, grid.rows - 1)"
                    :inert="locked"
                    @update:model-value="$event !== null && stepTo({ y: $event })"
                  />
                </template>
              </div>

              <template v-if="isMenu">
                <div
                  v-if="!menu.lines.value"
                  class="flex min-h-hit items-center gap-3 border-t border-line pt-4 text-body-sm"
                  role="status"
                  data-testid="osd-menu-state"
                >
                  <span class="min-w-0 flex-1" :class="menu.problem.value ? 'text-bad' : 'text-fg-muted'">{{
                    menu.problem.value ?? t('fc.osd.menu.reading')
                  }}</span>
                  <AppButton v-if="menu.problem.value" data-testid="osd-menu-retry" @click="menu.read()">
                    <template #icon><RefreshCw class="size-4" aria-hidden="true" /></template>
                    {{ t('fc.state.retry') }}
                  </AppButton>
                </div>
                <OsdMenuLineEditor
                  v-else-if="menuLine !== null"
                  :key="`${screen}/${menuLine}`"
                  :line="menuLine"
                  :current="menu.lines.value[menuLine - 1] ?? null"
                  :armed="armed"
                  :locked="locked"
                  :writing="menu.setting.value !== null"
                  @write="setLine"
                />
              </template>
              <p :id="helpId" class="m-0 text-caption text-fg-muted">
                {{ t(isMenu ? 'fc.osd.canvas.menuNote' : 'fc.osd.canvas.note') }}
              </p>
            </div>
          </div>
        </SettingsCard>

        <div class="grid items-start gap-5 2xl:grid-cols-2">
          <SettingsCard
            v-if="screenFields.length > 0"
            :title="t('fc.osd.screen.settings', { n: screen })"
            :description="t('fc.osd.screen.settingsHint')"
            data-testid="osd-screen-fields"
          >
            <div class="flex flex-col">
              <ParamField v-for="name in screenFields" :key="name" :name="name" />
            </div>
          </SettingsCard>
          <SettingsCard
            :title="t('fc.osd.switching.title')"
            :description="t('fc.osd.switching.hint')"
            data-testid="osd-switching"
          >
            <div class="flex flex-col"><ParamField v-for="name in SWITCHING" :key="name" :name="name" /></div>
          </SettingsCard>
          <SettingsCard :title="t('fc.osd.look.title')" data-testid="osd-look">
            <div class="flex flex-col"><ParamField v-for="name in LOOK" :key="name" :name="name" /></div>
          </SettingsCard>
          <SettingsCard
            :title="t('fc.osd.warnings.title')"
            :description="t('fc.osd.warnings.hint')"
            data-testid="osd-warnings"
          >
            <div class="flex flex-col"><ParamField v-for="name in warnings" :key="name" :name="name" /></div>
          </SettingsCard>
        </div>
      </template>
    </div>
  </ParamsReady>
</template>
