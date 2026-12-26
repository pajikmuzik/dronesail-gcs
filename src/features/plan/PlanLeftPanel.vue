<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Download, FolderOpen, Redo2, Save, Trash2, Undo2, Upload, X } from '@lucide/vue'
import { AppButton, AppPopover, ConfirmDialog, IconButton, PanelCard, SegmentedControl } from '@/ui'
import type { MissionType, PlanFileFormat } from '@/services/gcsApi'
import { usePlanStore } from '@/stores/plan'
import { useGcsStore } from '@/stores/gcs'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import PlanItemList from './PlanItemList.vue'
import PlanStats from './PlanStats.vue'

/**
 * Plan, left column: which list is edited (mission, fence, rally), the
 * transfers to and from the vehicle and files, undo/redo, the list itself
 * and the mission's statistics.
 */
const { t } = useI18n()
const plan = usePlanStore()
const gcs = useGcsStore()

const vehicle = computed(() => gcs.activeVehicle)
const canTransfer = computed(() => !!vehicle.value && !vehicle.value.stale && !plan.transfer)
const listOptions = computed(() =>
  (['mission', 'fence', 'rally'] as MissionType[]).map((value) => ({
    value,
    label: t(`plan.lists.${value}`),
  })),
)
const active = computed({
  get: () => plan.activeList,
  set: (value: MissionType) => {
    plan.activeList = value
    plan.select(null)
    plan.setTool('point')
  },
})
const what = computed(() => t(`plan.lists.${plan.activeList}`))

/** Same hold as a forced arm: writing to an armed vehicle is as deliberate. */
const ARMED_WRITE_HOLD_MS = 1500
const armedDialog = useVehicleDialog()
const clearDialog = ref(false)
const exportOpen = ref(false)

function write() {
  // Maintainer decision (M3): an armed vehicle takes a new list only after a
  // second confirmation, since AUTO follows it at once.
  if (vehicle.value?.armed) armedDialog.value = true
  else void plan.write()
}

function exportAs(format: PlanFileFormat) {
  exportOpen.value = false
  void plan.exportFile(format)
}

/** One fixed-height line: what is happening, or how the list relates to the vehicle. */
const status = computed<{ tone: 'ok' | 'warn' | 'muted' | 'busy'; text: string }>(() => {
  const transfer = plan.transfer
  if (transfer) {
    const p = vehicle.value?.mission_transfer
    const stage = p?.stage ?? (transfer.kind === 'read' ? 'download' : 'upload')
    const progress = p && p.total !== null ? t('plan.status.progress', { done: p.done, total: p.total }) : ''
    return {
      tone: 'busy',
      text: t(`plan.status.${stage}`, { what: t(`plan.lists.${transfer.type}`), progress }),
    }
  }
  if (!vehicle.value) return { tone: 'muted', text: t('plan.status.noVehicle') }
  switch (plan.matchesVehicle(plan.activeList)) {
    case true:
      return { tone: 'ok', text: t('plan.status.matches') }
    case false:
      return { tone: 'warn', text: t('plan.status.differs') }
    default:
      return { tone: 'muted', text: t('plan.status.unknown') }
  }
})
</script>

<template>
  <PanelCard class="above-dock h-full" data-testid="plan-panel">
    <SegmentedControl v-model="active" :options="listOptions" :label="t('plan.listChoice')" size="sm" />

    <div class="grid grid-cols-2 gap-2">
      <AppButton
        variant="secondary"
        :disabled="!canTransfer"
        :loading="plan.transfer?.kind === 'read'"
        class="justify-start! px-3!"
        data-testid="plan-read"
        @click="plan.read()"
      >
        <Download class="size-4 shrink-0" aria-hidden="true" />
        {{ t('plan.read') }}
      </AppButton>
      <AppButton
        variant="primary"
        :disabled="!canTransfer"
        :loading="plan.transfer?.kind === 'write'"
        class="justify-start! px-3!"
        data-testid="plan-write"
        @click="write"
      >
        <Upload class="size-4 shrink-0" aria-hidden="true" />
        {{ t('plan.write') }}
      </AppButton>
    </div>

    <div class="flex items-center gap-1">
      <IconButton :label="t('plan.import')" data-testid="plan-import" @click="plan.importFile()">
        <FolderOpen class="size-4" aria-hidden="true" />
      </IconButton>
      <AppPopover v-model:open="exportOpen" side="bottom" align="start" :label="t('plan.export')">
        <template #trigger>
          <IconButton :label="t('plan.export')" data-testid="plan-export">
            <Save class="size-4" aria-hidden="true" />
          </IconButton>
        </template>
        <div class="flex w-56 flex-col gap-2">
          <AppButton variant="secondary" class="justify-start!" @click="exportAs('qgc_plan')">
            {{ t('plan.exportPlan') }}
          </AppButton>
          <AppButton variant="secondary" class="justify-start!" @click="exportAs('waypoints')">
            {{ t('plan.exportWaypoints', { what }) }}
          </AppButton>
        </div>
      </AppPopover>
      <IconButton
        :label="t('plan.undo')"
        :disabled="!plan.canUndo"
        data-testid="plan-undo"
        @click="plan.undo()"
      >
        <Undo2 class="size-4" aria-hidden="true" />
      </IconButton>
      <IconButton
        :label="t('plan.redo')"
        :disabled="!plan.canRedo"
        data-testid="plan-redo"
        @click="plan.redo()"
      >
        <Redo2 class="size-4" aria-hidden="true" />
      </IconButton>
      <span class="flex-1" />
      <IconButton
        :label="t('plan.clear', { what })"
        :disabled="plan.items.length === 0"
        data-testid="plan-clear"
        @click="clearDialog = true"
      >
        <Trash2 class="size-4" aria-hidden="true" />
      </IconButton>
    </div>

    <!-- Fixed height: the list below must not jump when the text changes. -->
    <div
      class="flex h-11 shrink-0 items-center gap-2 rounded-sm px-2 text-label leading-tight"
      :class="{
        'bg-ok-soft text-fg': status.tone === 'ok',
        'bg-warn-soft text-fg': status.tone === 'warn',
        'bg-accent-soft text-fg': status.tone === 'busy',
        'bg-surface-2 text-fg-muted': status.tone === 'muted',
      }"
      role="status"
      data-testid="plan-status"
    >
      <span class="min-w-0 flex-1">{{ status.text }}</span>
      <IconButton
        v-if="plan.transfer"
        :label="t('plan.cancelTransfer')"
        class="-mr-2"
        data-testid="plan-cancel"
        @click="plan.cancelTransfer()"
      >
        <X class="size-4" aria-hidden="true" />
      </IconButton>
    </div>

    <PlanItemList class="min-h-0 flex-1" />
    <PlanStats v-if="plan.activeList === 'mission'" />

    <ConfirmDialog
      v-model:open="armedDialog"
      :title="t('plan.armedWrite.title', { what })"
      :description="t('plan.armedWrite.description', { system: vehicle?.system_id ?? '—', what })"
      :confirm-label="t('plan.armedWrite.confirm')"
      tone="danger"
      :hold-ms="ARMED_WRITE_HOLD_MS"
      @confirm="plan.write()"
    />
    <ConfirmDialog
      v-model:open="clearDialog"
      :title="t('plan.clearConfirm.title', { what })"
      :description="t('plan.clearConfirm.description')"
      :confirm-label="t('plan.clearConfirm.confirm')"
      @confirm="plan.clear()"
    />
  </PanelCard>
</template>
