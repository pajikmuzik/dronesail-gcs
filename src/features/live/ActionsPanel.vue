<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { OctagonX, Power, RotateCcw, SlidersHorizontal } from '@lucide/vue'
import { AppButton, AppDialog, ConfirmDialog, HoldButton, IconButton, PanelCard, SelectField } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { usePlanStore } from '@/stores/plan'
import { useFlightStore } from '@/stores/flight'
import { useSettingsStore } from '@/stores/settings'
import { useUnits } from '@/composables/useUnits'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import type { VehicleAction, VehicleInfo } from '@/services/gcsApi'
import { DEFAULT_SETTINGS } from '@/services/settingsApi'
import { actionsFor } from './vehicleActions'
import {
  actionsForFamily,
  DEFAULT_ACTIONS,
  SAFETY_ITEMS,
  upgradeActions,
  type ActionDef,
} from './actionCatalog'
import { knownIds, useLiveLayout } from './liveLayout'
import ActionValueRow from './ActionValueRow.vue'
import LayoutEditor from './LayoutEditor.vue'

const DEFAULT_TAKEOFF_ALT_M = DEFAULT_SETTINGS.takeoff_alt_m ?? 10
const FORCE_ARM_HOLD_MS = 1500

/**
 * Flight actions for the active vehicle: a grid of same-size items the
 * pilot picked for this vehicle family (Arm, the flight mode list and the
 * E-stop included). Actions that need a value (takeoff altitude, new
 * altitude or speed) open a small dialog for it. Every action reports its result (accepted /
 * refused with the vehicle's reason / no answer) as a toast.
 *
 * Safety (ADR 0005 and the M2 decisions), unchanged by customising:
 * - Every family's default grid has Arm, the mode list and the E-stop; the
 *   editor warns when Arm or the E-stop is taken off.
 * - Arm and Disarm ask for confirmation, and the question closes when the
 *   armed state changes meanwhile; force-arm needs a hold in a dialog
 *   and is never a fallback; takeoff needs an armed vehicle and a hold.
 * - E-stop (force disarm) works only while armed (disabled otherwise) and is
 *   sent as soon as the hold is complete, with no question after it (ADR 0026).
 * - Reboot (top-right icon) asks first and is allowed only while disarmed.
 * - Nothing started for one vehicle reaches another: when another vehicle
 *   becomes active, dialogs close and holds start over. The E-stop instead
 *   stays with the vehicle it was pressed for, so an emergency is not lost.
 * - The layout keeps its size as the vehicle's state changes.
 */
const { t } = useI18n()
const gcs = useGcsStore()
const plan = usePlanStore()
const flight = useFlightStore()
const settings = useSettingsStore()
const units = useUnits()
const live = useLiveLayout()

const vehicle = computed(() => gcs.activeVehicle)
const available = computed(() => vehicle.value !== null && !vehicle.value.stale)
const armed = computed(() => vehicle.value?.armed ?? false)
const set = computed(() => (vehicle.value ? actionsFor(vehicle.value.class) : null))

watch(
  () => vehicle.value?.class,
  (vehicleClass) => vehicleClass && void flight.loadModes(vehicleClass),
  { immediate: true },
)

const modes = computed(() => (vehicle.value ? (flight.modes[vehicle.value.class] ?? []) : []))
const modeOptions = computed(() => modes.value.map((m) => ({ value: String(m.number), label: m.name })))
const mode = computed<string | undefined>({
  get: () => (vehicle.value ? String(vehicle.value.custom_mode) : undefined),
  set: (value) => {
    if (value === undefined || !vehicle.value) return
    const name = modeOptions.value.find((o) => o.value === value)?.label ?? value
    void run({ kind: 'set_mode', custom_mode: Number(value) }, t('flight.action.setMode', { mode: name }))
  },
})

function run(action: VehicleAction, label: string) {
  if (!vehicle.value) return Promise.resolve(false)
  return flight.run(vehicle.value.system_id, action, label)
}

// ---- arm / disarm -------------------------------------------------------
const armDialog = useVehicleDialog()
// The question would turn into its opposite: "Disarm" on a vehicle that has
// just disarmed itself after landing would arm it.
watch(armed, () => (armDialog.value = false))
function confirmArm() {
  void run(
    armed.value ? { kind: 'disarm' } : { kind: 'arm' },
    armed.value ? t('flight.action.disarm') : t('flight.action.arm'),
  )
}

// ---- values for takeoff, altitude and speed ------------------------------
/** The saved takeoff altitude, in display units. */
const savedTakeoffAlt = () =>
  Math.round(units.altitudeFromMetres(settings.settings.takeoff_alt_m ?? DEFAULT_TAKEOFF_ALT_M))
const takeoffAlt = ref<number | null>(savedTakeoffAlt())
watch(
  () => [settings.settings.takeoff_alt_m, units.imperial.value] as const,
  () => (takeoffAlt.value = savedTakeoffAlt()),
)
const newAlt = ref<number | null>(null)
const newSpeed = ref<number | null>(null)

/** The field of an action with a value, bound to the shared refs above. */
function field(def: ActionDef) {
  switch (def.input) {
    case 'takeoff_altitude':
      return {
        model: takeoffAlt,
        label: t('flight.takeoffAlt'),
        unit: units.altitudeUnit.value,
        min: 1,
        max: units.imperial.value ? 1600 : 500,
        note: set.value?.takeoffUsesParam ? t('flight.takeoffParam') : undefined,
      }
    case 'altitude':
      return { model: newAlt, label: t('flight.newAlt'), unit: units.altitudeUnit.value, min: 1 }
    default:
      return { model: newSpeed, label: t('flight.newSpeed'), unit: units.speedUnit.value, min: 0, step: 0.5 }
  }
}

// ---- the catalogue and the pilot's grid ----------------------------------
const catalog = computed(() => actionsForFamily(live.family.value))
const catalogIds = computed(() => new Set(catalog.value.map((d) => d.id)))
const defaults = computed(() => DEFAULT_ACTIONS[live.family.value])
const selected = computed(() => {
  const saved = live.layout.value.actions
  const ids = saved ? upgradeActions(saved, live.layout.value.actions_version ?? 0) : defaults.value
  return knownIds(ids, catalogIds.value)
})
const byId = computed(() => new Map(catalog.value.map((d) => [d.id, d])))
const gridItems = computed(() => selected.value.flatMap((id) => byId.value.get(id) ?? []))

const COMMAND_LABEL: Record<string, string> = {
  arm: 'live.actions.items.arm',
  mode_list: 'live.actions.items.modeList',
  estop: 'flight.action.emergencyStop',
  takeoff: 'flight.action.takeoff',
  land: 'flight.action.land',
  hold: 'flight.action.hold',
  rtl: 'flight.action.rtl',
  change_altitude: 'flight.action.changeAltitude',
  change_speed: 'flight.action.changeSpeed',
  force_arm: 'flight.action.forceArm',
  start_mission: 'flight.action.startMission',
}
const label = (def: ActionDef) => def.mode ?? t(COMMAND_LABEL[def.id] ?? def.id)
const goLabel = (def: ActionDef) => (def.id === 'takeoff' ? t('flight.holdTakeoff') : t('flight.apply'))

const BUSY_KIND: Record<string, VehicleAction['kind']> = {
  takeoff: 'takeoff',
  land: 'land',
  hold: 'hold',
  rtl: 'return_to_launch',
  change_altitude: 'change_altitude',
  change_speed: 'change_speed',
  force_arm: 'force_arm',
  start_mission: 'start_mission',
}
/**
 * A mission beyond home is on the vehicle: from the list this app last read
 * or wrote, else MISSION_CURRENT.total (home excluded). Unknown (ArduPilot
 * sends 0 both for "home only" and without the field): the vehicle decides.
 */
const hasMission = computed(() => {
  const list = plan.vehicleList('mission')
  if (list) return list.length > 1
  const total = vehicle.value?.telemetry.mission?.total
  return total == null || total >= 1
})
const busy = (kind: VehicleAction['kind']) => flight.pending.has(kind)
const itemBusy = (def: ActionDef) => busy(def.mode ? 'set_mode' : (BUSY_KIND[def.id] ?? 'set_mode'))
const modeNumber = (name: string) => modes.value.find((m) => m.name === name)?.number
const activeMode = (def: ActionDef) => def.mode !== undefined && vehicle.value?.mode_name === def.mode

/** Can the action be sent now (vehicle state and a value, if it needs one)? */
function enabled(def: ActionDef): boolean {
  if (!available.value) return false
  if (def.needs === 'armed' && !armed.value) return false
  if (def.needs === 'disarmed' && armed.value) return false
  if (def.mode !== undefined) return modeNumber(def.mode) !== undefined
  switch (def.input) {
    case 'takeoff_altitude':
      return !!set.value?.takeoffUsesParam || (takeoffAlt.value !== null && takeoffAlt.value > 0)
    case 'altitude':
      return newAlt.value !== null
    case 'speed':
      return newSpeed.value !== null
    default:
      return true
  }
}

/** Sends an action whose value and confirmation are already settled. */
function go(def: ActionDef) {
  if (!enabled(def)) return
  if (def.mode !== undefined) {
    const number = modeNumber(def.mode)
    if (number !== undefined)
      void run({ kind: 'set_mode', custom_mode: number }, t('flight.action.setMode', { mode: def.mode }))
    return
  }
  switch (def.id) {
    case 'takeoff': {
      if (takeoffAlt.value === null) return
      const metres = units.altitudeToMetres(takeoffAlt.value)
      if (!set.value?.takeoffUsesParam) void settings.update({ takeoff_alt_m: metres })
      void run({ kind: 'takeoff', alt_rel_m: metres }, label(def))
      return
    }
    case 'land':
      void run({ kind: 'land' }, label(def))
      return
    case 'hold':
      void run({ kind: 'hold' }, label(def))
      return
    case 'rtl':
      void run({ kind: 'return_to_launch' }, label(def))
      return
    case 'change_altitude':
      if (newAlt.value !== null)
        void run({ kind: 'change_altitude', alt_rel_m: units.altitudeToMetres(newAlt.value) }, label(def))
      return
    case 'change_speed':
      if (newSpeed.value !== null)
        void run({ kind: 'change_speed', speed_mps: units.speedToMps(newSpeed.value) }, label(def))
      return
    case 'force_arm':
      forceArmDialog.value = true
      return
    case 'start_mission':
      void run({ kind: 'start_mission' }, label(def))
  }
}

// ---- value dialog ---------------------------------------------------------
/** The action whose value is being entered, if any. */
const valueDef = ref<ActionDef | null>(null)
const valueDialog = computed({
  get: () => valueDef.value !== null,
  set: (open) => {
    if (!open) valueDef.value = null
  },
})
watch(
  () => vehicle.value?.system_id,
  () => (valueDef.value = null),
)
/** A grid button: actions with a value open their dialog, the rest go at once. */
function press(def: ActionDef) {
  if (def.input) valueDef.value = def
  else go(def)
}
/** The button only checks the vehicle state; the value is checked in the dialog. */
const buttonEnabled = (def: ActionDef) => enabled({ ...def, input: undefined })
function dialogDescription(def: ActionDef) {
  const key = def.id === 'takeoff' && set.value?.takeoffUsesParam ? 'takeoffParam' : def.id
  return t(`live.actions.dialog.${key}`)
}
function goFromDialog(def: ActionDef) {
  go(def)
  valueDef.value = null
}

// ---- force arm, reboot, E-stop, customising -----------------------------
const forceArmDialog = useVehicleDialog()
const rebootDialog = useVehicleDialog()
const canReboot = computed(() => available.value && !armed.value)

const isPlane = computed(() => vehicle.value?.class === 'plane' || vehicle.value?.class === 'quad_plane')
/** On a plane the button says that the aircraft glides or falls (ADR 0005). */
const estopLabel = computed(() => (isPlane.value ? t('flight.estop.planeLabel') : t('flight.estop.label')))
/** The vehicle that was active when the E-stop was pressed; the stop goes to it alone. */
let estopFor: VehicleInfo['system_id'] | null = null
function aimEstop(event: Event) {
  // A held key repeats: only its first press counts.
  if (event instanceof KeyboardEvent && event.repeat) return
  estopFor = vehicle.value?.system_id ?? null
}
function emergencyStop() {
  if (estopFor !== null)
    void flight.run(estopFor, { kind: 'emergency_stop' }, t('flight.action.emergencyStop'))
}

/** Every grid cell: full height of its row, icon and text on the left. */
const CELL = 'h-full justify-start! px-3! text-left leading-tight whitespace-normal!'

const editing = ref(false)
const missingSafety = (ids: readonly string[]) =>
  SAFETY_ITEMS.filter((id) => byId.value.has(id) && !ids.includes(id))
const familyName = computed(() => t(`live.family.${live.family.value}`))
const pickerItems = computed(() =>
  catalog.value.map((d) => ({
    id: d.id,
    label: d.mode ? t('live.actions.modeItem', { mode: d.mode }) : label(d),
    hint: d.mode ? t('live.actions.modeHint') : t(`live.actions.hints.${d.id}`),
  })),
)
</script>

<template>
  <PanelCard data-testid="actions-panel">
    <div class="-my-2 flex items-center gap-1">
      <h2 class="m-0 min-w-0 flex-1 px-1 text-label font-semibold text-fg-muted">
        {{ t('live.actions.title') }}
      </h2>
      <IconButton
        :label="t('live.actions.customise', { family: familyName })"
        data-testid="customise-actions"
        @click="editing = true"
      >
        <SlidersHorizontal class="size-4" aria-hidden="true" />
      </IconButton>
      <IconButton
        :label="canReboot ? t('flight.action.reboot') : t('live.actions.rebootDisarmedOnly')"
        :disabled="!canReboot"
        class="disabled:cursor-not-allowed disabled:opacity-40"
        data-testid="reboot-button"
        @click="rebootDialog = true"
      >
        <RotateCcw class="size-4" aria-hidden="true" />
      </IconButton>
    </div>

    <!-- The pilot's grid: every item the same size, icon and text on the left. -->
    <div class="grid auto-rows-fr grid-cols-2 gap-2" data-testid="action-grid">
      <template v-for="def in gridItems" :key="def.id">
        <AppButton
          v-if="def.control === 'arm'"
          :variant="armed ? 'secondary' : 'primary'"
          :disabled="!available"
          :loading="busy('arm') || busy('disarm')"
          :class="CELL"
          data-action="arm"
          data-testid="arm-button"
          @click="armDialog = true"
        >
          <Power class="size-4 shrink-0" aria-hidden="true" />
          {{ armed ? t('flight.action.disarm') : t('flight.action.arm') }}
        </AppButton>
        <!-- Keyed by vehicle: an open list closes when another one becomes active. -->
        <SelectField
          v-else-if="def.control === 'mode_list'"
          :key="`${vehicle?.system_id}:${vehicle?.class}`"
          v-model="mode"
          :label="t('flight.mode')"
          hide-label
          :options="modeOptions"
          :placeholder="vehicle?.mode_name ?? t('flight.noMode')"
          class="h-full [&>[role=combobox]]:flex-1"
          :class="{ 'pointer-events-none opacity-50': !available }"
          data-action="mode_list"
          data-testid="mode-select"
        />
        <!-- E-stop: usable only while armed; disabled (not hidden) otherwise, so no hole. -->
        <div v-else-if="def.control === 'estop'" data-action="estop" data-testid="estop-slot">
          <HoldButton
            :label="estopLabel"
            :disabled="!armed || !available"
            :class="CELL"
            class="w-full"
            data-testid="estop-button"
            @pointerdown="aimEstop"
            @keydown="aimEstop"
            @confirm="emergencyStop"
          >
            <template #icon><OctagonX class="size-4 shrink-0" aria-hidden="true" /></template>
          </HoldButton>
        </div>
        <!-- Hold items (start mission): disabled, never hidden, when not allowed. -->
        <HoldButton
          v-else-if="def.control === 'hold'"
          :key="`${def.id}:${vehicle?.system_id}`"
          :label="label(def)"
          :disabled="!enabled(def) || !hasMission"
          :class="CELL"
          class="w-full"
          :title="def.id === 'start_mission' && !hasMission ? t('flight.unavailable.no_mission') : undefined"
          :data-action="def.id"
          @confirm="go(def)"
        >
          <template #icon
            ><component :is="def.icon" v-if="def.icon" class="size-4 shrink-0" aria-hidden="true"
          /></template>
        </HoldButton>
        <AppButton
          v-else
          :variant="def.id === 'force_arm' ? 'danger' : 'secondary'"
          :disabled="!buttonEnabled(def)"
          :loading="itemBusy(def)"
          :aria-pressed="def.mode ? activeMode(def) : undefined"
          :aria-haspopup="def.input ? 'dialog' : undefined"
          :class="[CELL, { 'ring-2 ring-accent ring-inset': activeMode(def) }]"
          :data-action="def.id"
          @click="press(def)"
        >
          <component :is="def.icon" v-if="def.icon" class="size-4 shrink-0" aria-hidden="true" />
          {{ label(def) }}
        </AppButton>
      </template>
    </div>

    <AppDialog
      v-model:open="valueDialog"
      :title="valueDef ? label(valueDef) : ''"
      :description="valueDef ? dialogDescription(valueDef) : undefined"
      width="sm"
    >
      <ActionValueRow
        v-if="valueDef"
        v-model="field(valueDef).model.value"
        :label="goLabel(valueDef)"
        :field-label="field(valueDef).label"
        :unit="field(valueDef).unit"
        :min="field(valueDef).min"
        :max="field(valueDef).max"
        :step="field(valueDef).step"
        :note="field(valueDef).note"
        :hold="valueDef.confirm === 'hold'"
        :disabled="!enabled(valueDef)"
        :loading="itemBusy(valueDef)"
        data-testid="value-dialog"
        @go="valueDef && goFromDialog(valueDef)"
      />
    </AppDialog>
    <ConfirmDialog
      v-model:open="armDialog"
      :title="armed ? t('flight.disarmDialog.title') : t('flight.armDialog.title')"
      :description="armed ? t('flight.disarmDialog.description') : t('flight.armDialog.description')"
      :confirm-label="armed ? t('flight.action.disarm') : t('flight.action.arm')"
      :tone="armed ? 'default' : 'danger'"
      @confirm="confirmArm"
    />
    <ConfirmDialog
      v-model:open="forceArmDialog"
      :title="t('flight.forceArmDialog.title')"
      :description="t('flight.forceArmDialog.description')"
      :confirm-label="t('flight.action.forceArm')"
      tone="danger"
      :hold-ms="FORCE_ARM_HOLD_MS"
      @confirm="run({ kind: 'force_arm' }, t('flight.action.forceArm'))"
    />
    <ConfirmDialog
      v-model:open="rebootDialog"
      :title="t('flight.rebootDialog.title')"
      :description="t('flight.rebootDialog.description')"
      :confirm-label="t('flight.action.reboot')"
      data-testid="reboot-dialog"
      @confirm="run({ kind: 'reboot' }, t('flight.action.reboot'))"
    />
    <LayoutEditor
      v-model:open="editing"
      :title="t('live.actions.editorTitle', { family: familyName })"
      :description="t('live.actions.editorDescription')"
      :items="pickerItems"
      :selected="selected"
      :defaults="defaults"
      @save="(ids) => live.save('actions', ids, defaults)"
    >
      <template #default="{ ids }">
        <p
          v-for="id in missingSafety(ids)"
          :key="id"
          role="alert"
          class="m-0 mt-2 rounded-sm bg-warn-soft px-3 py-2 text-body-sm text-fg first:mt-0"
          :data-warning="id"
        >
          {{ t(`live.actions.safetyWarning.${id}`) }}
        </p>
      </template>
    </LayoutEditor>
  </PanelCard>
</template>
