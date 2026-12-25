<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Route } from '@lucide/vue'
import { StateView } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { usePlanStore } from '@/stores/plan'
import { useGcsStore } from '@/stores/gcs'
import { fenceShapes } from './planModel'
import { useItemText } from './itemText'

/**
 * The active list. Mission rows are numbered like the vehicle numbers them
 * (home is 0); fence rows are shapes; rally rows are points. A row selects
 * its item for the editor on the right and on the map.
 */
const { t } = useI18n()
const plan = usePlanStore()
const gcs = useGcsStore()
const units = useUnits()
const { commandName, missionDetail, altitudeText } = useItemText()
const list = ref<HTMLElement | null>(null)

interface Row {
  uid: number
  badge: string
  title: string
  detail: string
  current: boolean
}

const currentSeq = computed(() =>
  plan.matchesVehicle('mission') === true ? (gcs.activeVehicle?.telemetry.mission?.seq ?? null) : null,
)

const rows = computed<Row[]>(() => {
  switch (plan.activeList) {
    case 'mission':
      return plan.doc.mission.map((item, seq) => ({
        uid: item.uid,
        badge: seq === 0 ? t('map.homeLetter') : String(seq),
        title: seq === 0 ? t('plan.commands.home') : commandName(item.command),
        detail: seq === 0 ? t('plan.list.plannedHome') : missionDetail(item),
        current: seq > 0 && seq === currentSeq.value,
      }))
    case 'fence':
      return fenceShapes(plan.doc.fence).map((shape, i) => {
        const item = shape.kind === 'polygon' ? shape.items[0]! : shape.item
        let detail = ''
        if (shape.kind === 'polygon') detail = t('plan.list.vertices', { count: shape.items.length })
        else if (shape.kind === 'circle') {
          const r = units.altitude(shape.item.param1, 0)
          detail = t('plan.list.radius', { value: r.text, unit: r.unit })
        } else detail = t('plan.list.positionOnly')
        const title =
          shape.kind === 'polygon'
            ? t(shape.inclusion ? 'plan.fence.keepInPolygon' : 'plan.fence.keepOutPolygon')
            : shape.kind === 'circle'
              ? t(shape.inclusion ? 'plan.fence.keepInCircle' : 'plan.fence.keepOutCircle')
              : t('plan.commands.fenceReturn')
        return { uid: item.uid, badge: String(i + 1), title, detail, current: false }
      })
    case 'rally':
      return plan.doc.rally.map((item, i) => ({
        uid: item.uid,
        badge: String(i + 1),
        title: t('plan.commands.rallyPoint'),
        detail: altitudeText(item),
        current: false,
      }))
  }
  return []
})

/** A fence row stays selected while any of its vertices is. */
const selectedRow = computed(() => {
  if (plan.activeList !== 'fence') return plan.selected
  const shape = fenceShapes(plan.doc.fence).find((s) =>
    s.kind === 'polygon' ? s.items.some((v) => v.uid === plan.selected) : s.item.uid === plan.selected,
  )
  if (!shape) return null
  return shape.kind === 'polygon' ? shape.items[0]!.uid : shape.item.uid
})

// Keep the selection in view when it is picked on the map.
watch(selectedRow, async (uid) => {
  await nextTick()
  list.value?.querySelector(`[data-uid="${uid}"]`)?.scrollIntoView?.({ block: 'nearest' })
})
</script>

<template>
  <div ref="list" class="scroll-y -mr-(--scrollbar) min-h-0" data-testid="plan-list">
    <StateView
      v-if="rows.length === 0"
      :title="t('plan.emptyTitle')"
      :description="t(`plan.empty.${plan.activeList}`)"
    >
      <template #icon><Route class="size-6 text-fg-subtle" aria-hidden="true" /></template>
    </StateView>
    <ol v-else class="m-0 flex list-none flex-col gap-1 p-0">
      <li v-for="row in rows" :key="row.uid">
        <button
          type="button"
          class="flex min-h-11 w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left transition-colors"
          :class="row.uid === selectedRow ? 'bg-accent-soft' : 'hover:bg-surface-2'"
          :aria-current="row.uid === selectedRow || undefined"
          :data-uid="row.uid"
          data-testid="plan-row"
          @click="plan.select(row.uid)"
        >
          <span
            class="grid h-6 min-w-6 shrink-0 place-items-center rounded-pill px-1.5 text-caption font-bold tabular-nums"
            :class="row.current ? 'bg-ok text-on-accent' : 'bg-surface-2 text-fg'"
          >
            {{ row.badge }}
          </span>
          <span class="min-w-0 flex-1 leading-tight">
            <span class="block text-body-sm font-medium text-fg">{{ row.title }}</span>
            <span v-if="row.detail" class="block text-caption text-fg-muted">{{ row.detail }}</span>
          </span>
          <span v-if="row.current" class="shrink-0 text-caption font-semibold text-ok">{{
            t('plan.list.current')
          }}</span>
        </button>
      </li>
    </ol>
  </div>
</template>
