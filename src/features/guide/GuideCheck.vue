<script setup lang="ts">
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Activity, ListChecks, TriangleAlert } from '@lucide/vue'
import { AppButton } from '@/ui'
import { useUnits } from '@/composables/useUnits'
import { useGcsStore } from '@/stores/gcs'
import { vehicleClassKey } from '@/features/connect/linkText'
import { buildTiles } from '@/features/live/tileCatalog'

/** Step 2: what the vehicle says about itself, live. */
const emit = defineEmits<{ leave: [] }>()
const { t } = useI18n()
const router = useRouter()
const gcs = useGcsStore()
const units = useUnits()

const vehicle = computed(() => gcs.activeVehicle)

interface Row {
  id: string
  label: string
  value: string
  detail: string
  tone: string
}
const TONE = { ok: 'text-ok', warn: 'text-warn', bad: 'text-bad' }

const rows = computed<Row[]>(() => {
  const v = vehicle.value
  const tiles = buildTiles(['gps', 'battery'], {
    tm: v?.telemetry ?? null,
    t,
    units,
    lowBandwidth: gcs.links.some((l) => l.stream_profile === 'low_bandwidth'),
  })
  const prearm = v?.telemetry.health?.prearm
  const state = !v ? null : v.stale ? 'link_lost' : v.telemetry.health ? (prearm ?? 'unknown') : 'waiting'
  return [
    {
      id: 'vehicle',
      label: t('guide.check.vehicle'),
      value: v ? t(vehicleClassKey(v.class)) : '—',
      detail: v?.firmware_version ? t('guide.check.firmware', { version: v.firmware_version }) : '',
      tone: '',
    },
    ...tiles.map((tile) => {
      const stale = v?.stale || (tile.ageMs !== null && tile.ageMs > tile.staleAfterMs)
      return {
        id: tile.id,
        label: tile.label,
        value: tile.value === null ? '—' : [tile.value, tile.unit].filter(Boolean).join(' '),
        detail: tile.sub,
        tone: stale ? 'opacity-50' : tile.status ? TONE[tile.status] : '',
      }
    }),
    {
      id: 'prearm',
      label: t('guide.check.arming'),
      value: state ? t(`setup.prearm.state.${state}`) : '—',
      detail: '',
      tone: state === 'passing' ? 'text-ok' : state === 'failing' ? 'text-bad' : '',
    },
  ]
})

function openSettings(category: string, tab: string) {
  emit('leave')
  void router.push({ name: 'settings', params: { category, tab } })
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <p class="m-0 min-h-12 text-body-sm">
      {{ vehicle ? t('guide.check.intro') : t('guide.check.noVehicle') }}
    </p>
    <dl class="tabular m-0 flex flex-col rounded-md bg-surface-2 px-4 text-body-sm">
      <div
        v-for="row in rows"
        :key="row.id"
        class="grid min-h-12 grid-cols-[10rem_12rem_minmax(0,1fr)] items-center gap-3 border-b border-line last:border-b-0"
        :data-testid="`guide-row-${row.id}`"
      >
        <dt class="text-fg-muted">{{ row.label }}</dt>
        <dd class="m-0 font-medium" :class="row.tone">{{ row.value }}</dd>
        <dd class="m-0 truncate text-fg-muted">{{ row.detail }}</dd>
      </div>
    </dl>
    <p class="m-0 flex items-start gap-2 text-body-sm">
      <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warn" aria-hidden="true" />
      {{ t('guide.check.propellers') }}
    </p>
    <div class="flex flex-wrap gap-3">
      <AppButton data-testid="guide-setup" @click="openSettings('first-setup', 'overview')">
        <template #icon><ListChecks class="size-4" aria-hidden="true" /></template>
        {{ t('guide.check.openSetup') }}
      </AppButton>
      <AppButton data-testid="guide-health" @click="openSettings('sensors', 'health')">
        <template #icon><Activity class="size-4" aria-hidden="true" /></template>
        {{ t('guide.check.openHealth') }}
      </AppButton>
    </div>
  </div>
</template>
