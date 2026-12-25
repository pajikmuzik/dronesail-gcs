<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Plus, X } from '@lucide/vue'
import { AppButton, IconButton } from '@/ui'
import type { LatLon } from './geo'

/**
 * The points of a polygon, editable as numbers: one compact row per point
 * (number, latitude, longitude, remove). A value is applied when the field
 * is left or Enter is pressed; an invalid one snaps back.
 */
const props = withDefaults(
  defineProps<{
    points: readonly LatLon[]
    /** Index of the highlighted point. */
    selected?: number | null
    /** Points can't be removed below this count. */
    minPoints?: number
    /** Offer "Add point", halfway from the highlighted point to the next. */
    canInsert?: boolean
  }>(),
  { selected: null, minPoints: 0, canInsert: false },
)
const emit = defineEmits<{
  move: [index: number, at: LatLon]
  remove: [index: number]
  select: [index: number]
  insert: [index: number]
}>()
const { t } = useI18n()

/** "+" adds after the highlighted point, else after the last one. */
const insertIndex = computed(() =>
  props.selected !== null && props.selected >= 0 && props.selected < props.points.length
    ? props.selected
    : props.points.length - 1,
)

/** Seven decimals: about 1 cm, the precision of a MAVLink position. */
const DECIMALS = 7
const show = (v: number) => v.toFixed(DECIMALS)

function commit(index: number, field: 'lat' | 'lon', event: Event) {
  const input = event.target as HTMLInputElement
  const value = Number(input.value.replace(',', '.'))
  const limit = field === 'lat' ? 90 : 180
  const point = props.points[index]
  if (!point) return
  if (!Number.isFinite(value) || Math.abs(value) > limit || input.value.trim() === '') {
    input.value = show(point[field])
    return
  }
  if (value !== point[field]) emit('move', index, { ...point, [field]: value })
}
</script>

<template>
  <div class="flex flex-col gap-1" data-testid="point-list">
    <div class="grid grid-cols-[1.5rem_1fr_1fr_2.75rem] gap-1 px-1 text-caption text-fg-muted">
      <span />
      <span>{{ t('plan.params.latitude') }}</span>
      <span>{{ t('plan.params.longitude') }}</span>
      <span />
    </div>
    <ol class="m-0 flex list-none flex-col gap-1 p-0">
      <li v-for="(p, i) in points" :key="i">
        <div
          class="grid grid-cols-[1.5rem_1fr_1fr_2.75rem] items-center gap-1 rounded-sm"
          :class="{ 'bg-accent-soft': i === selected }"
          data-testid="point-row"
        >
          <button
            type="button"
            class="grid h-11 place-items-center rounded-sm text-caption font-semibold text-fg tabular-nums"
            :aria-label="t('plan.points.select', { n: i + 1 })"
            @click="emit('select', i)"
          >
            {{ i + 1 }}
          </button>
          <input
            :value="show(p.lat)"
            inputmode="decimal"
            class="tabular h-11 w-full min-w-0 rounded-sm bg-surface-2 px-1.5 text-caption text-fg shadow-[inset_0_0_0_1px_var(--line)] outline-none focus:shadow-[inset_0_0_0_2px_var(--accent)]"
            :aria-label="t('plan.points.lat', { n: i + 1 })"
            @focus="emit('select', i)"
            @change="commit(i, 'lat', $event)"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
          />
          <input
            :value="show(p.lon)"
            inputmode="decimal"
            class="tabular h-11 w-full min-w-0 rounded-sm bg-surface-2 px-1.5 text-caption text-fg shadow-[inset_0_0_0_1px_var(--line)] outline-none focus:shadow-[inset_0_0_0_2px_var(--accent)]"
            :aria-label="t('plan.points.lon', { n: i + 1 })"
            @focus="emit('select', i)"
            @change="commit(i, 'lon', $event)"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
          />
          <IconButton
            :label="t('plan.points.remove', { n: i + 1 })"
            :disabled="points.length <= minPoints"
            class="disabled:cursor-not-allowed disabled:opacity-35"
            data-testid="point-remove"
            @click="emit('remove', i)"
          >
            <X class="size-4" aria-hidden="true" />
          </IconButton>
        </div>
      </li>
    </ol>
    <!-- Always shown, so the list never jumps when the selection changes. -->
    <AppButton
      v-if="canInsert"
      variant="ghost"
      :disabled="points.length < 2"
      class="justify-start! px-2!"
      data-testid="point-insert"
      @click="emit('insert', insertIndex)"
    >
      <Plus class="size-4 shrink-0" aria-hidden="true" />
      {{ t('plan.points.insertAfter', { n: insertIndex + 1 }) }}
    </AppButton>
  </div>
</template>
