<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useUnits } from '@/composables/useUnits'
import { usePlanStore } from '@/stores/plan'
import { missionStats, stripUid } from './planModel'

/**
 * Mission statistics: path length, estimated time and battery use. The time
 * is the horizontal path at the cruise speed plus holds and delays; battery
 * use needs the endurance the pilot entered (otherwise "—").
 */
const { t } = useI18n()
const plan = usePlanStore()
const units = useUnits()

const stats = computed(() =>
  missionStats(plan.doc.mission.map(stripUid), plan.cruiseSpeedMps[plan.family] ?? null),
)

function duration(s: number | null): string {
  if (s === null) return '—'
  const total = Math.round(s)
  const m = Math.floor(total / 60)
  const sec = total % 60
  return m >= 60
    ? `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
    : `${m}:${String(sec).padStart(2, '0')}`
}

const cells = computed(() => {
  const s = stats.value
  const d = units.distance(plan.doc.mission.length > 1 ? s.distanceM : null)
  // Long distances drop decimals so the tile never overflows.
  const distanceText = d.value !== null && d.value >= 100 ? d.value.toFixed(0) : d.text
  const endurance = plan.enduranceMin
  const battery = s.timeS !== null && endurance && endurance > 0 ? (s.timeS / (endurance * 60)) * 100 : null
  // "+": the mission ends in a loiter or loop that never ends.
  const endless = s.endless ? t('plan.stats.endlessMark') : ''
  return [
    {
      key: 'distance',
      label: t('plan.stats.distance'),
      value: `${distanceText}${endless}`,
      unit: d.value === null ? '' : d.unit,
    },
    {
      key: 'time',
      label: t('plan.stats.time'),
      value: `${duration(plan.doc.mission.length > 1 ? s.timeS : null)}${endless}`,
      unit: '',
    },
    {
      key: 'battery',
      label: t('plan.stats.battery'),
      value: battery === null ? '—' : battery.toFixed(0),
      unit: battery === null ? '' : '%',
      warn: battery !== null && battery > 80,
    },
    { key: 'items', label: t('plan.stats.items'), value: String(s.navItems), unit: '' },
  ]
})
</script>

<template>
  <div class="grid shrink-0 grid-cols-4 gap-1 border-t border-line pt-2" data-testid="plan-stats">
    <div
      v-for="c in cells"
      :key="c.key"
      class="min-w-0 rounded-sm bg-surface-2 px-2 py-1.5"
      :title="stats.endless && c.key !== 'items' ? t('plan.stats.endless') : undefined"
      :data-stat="c.key"
    >
      <div class="text-caption leading-tight text-fg-muted">{{ c.label }}</div>
      <div
        class="text-body-sm font-semibold tabular-nums leading-tight"
        :class="{ 'text-bad': 'warn' in c && c.warn }"
      >
        {{ c.value
        }}<span v-if="c.unit" class="ml-0.5 text-caption font-normal text-fg-muted">{{ c.unit }}</span>
      </div>
    </div>
  </div>
</template>
