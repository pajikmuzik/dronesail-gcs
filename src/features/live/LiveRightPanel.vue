<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SlidersHorizontal } from '@lucide/vue'
import { IconButton, PanelCard, StatusPill, Tile } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useUnits } from '@/composables/useUnits'
import { buildTiles, DEFAULT_TILES, TILE_IDS, TILES } from './tileCatalog'
import { knownIds, useLiveLayout } from './liveLayout'
import LayoutEditor from './LayoutEditor.vue'
import TunePanel from './TunePanel.vue'

/**
 * Live view, right column: vehicle state and the telemetry tiles the pilot
 * picked for this vehicle family. Unknown values render "—" (never 0); each
 * tile greys out when its topic goes stale. Text wraps instead of being cut.
 */
const { t } = useI18n()
const gcs = useGcsStore()
const units = useUnits()
const live = useLiveLayout()

const vehicle = computed(() => gcs.activeVehicle)
const lowBandwidth = computed(() => {
  const link = gcs.links.find((l) => vehicle.value?.links.includes(l.id))
  return link?.stream_profile === 'low_bandwidth'
})

const pill = computed<{ label: string; tone: 'neutral' | 'ok' | 'warn' | 'bad' }>(() => {
  const v = vehicle.value
  if (!v) return { label: t('live.status.noVehicle'), tone: 'neutral' }
  const mode = v.mode_name ?? t('flight.noMode')
  if (v.stale) return { label: t('live.status.linkLost'), tone: 'warn' }
  return v.armed
    ? { label: t('live.status.armed', { mode }), tone: 'bad' }
    : { label: t('live.status.disarmed', { mode }), tone: 'ok' }
})

const defaults = computed(() => DEFAULT_TILES[live.family.value])
const selected = computed(() => knownIds(live.layout.value.tiles ?? defaults.value, TILE_IDS))
const tiles = computed(() =>
  buildTiles(selected.value, {
    tm: vehicle.value?.telemetry ?? null,
    t,
    units,
    lowBandwidth: lowBandwidth.value,
  }),
)

const editing = ref(false)
const pickerItems = computed(() => TILES.map((d) => ({ id: d.id, label: t(d.labelKey), hint: t(d.hintKey) })))

const positionLine = computed(() => {
  const p = vehicle.value?.telemetry.position
  return t('live.position', {
    lat: p?.lat_deg === null || p?.lat_deg === undefined ? '—' : p.lat_deg.toFixed(6),
    lon: p?.lon_deg === null || p?.lon_deg === undefined ? '—' : p.lon_deg.toFixed(6),
  })
})
</script>

<template>
  <div class="flex h-full flex-col gap-3">
    <PanelCard class="flex-1 last:above-dock">
      <StatusPill :label="pill.label" :tone="pill.tone" size="lg" data-testid="vehicle-pill" />
      <div
        class="grid min-h-0 grid-cols-2 scroll-y -mr-(--scrollbar) content-start gap-2"
        data-testid="tiles"
      >
        <Tile
          v-for="tile in tiles"
          :key="tile.id"
          :label="tile.label"
          :value="tile.value"
          :unit="tile.unit"
          :sub="tile.sub"
          :status="tile.status"
          :age-ms="tile.ageMs"
          :stale-after-ms="tile.staleAfterMs"
          :data-tile="tile.id"
        />
      </div>
      <div class="-my-3 flex items-center gap-2">
        <p class="tabular m-0 min-w-0 flex-1 px-1 text-caption text-fg-muted" data-testid="position-line">
          {{ positionLine }}
        </p>
        <IconButton
          :label="t('live.customiseTiles', { family: t(`live.family.${live.family.value}`) })"
          data-testid="customise-tiles"
          @click="editing = true"
        >
          <SlidersHorizontal class="size-4" aria-hidden="true" />
        </IconButton>
      </div>

      <LayoutEditor
        v-model:open="editing"
        :title="t('live.tileEditor.title', { family: t(`live.family.${live.family.value}`) })"
        :description="t('live.tileEditor.description')"
        :items="pickerItems"
        :selected="selected"
        :defaults="defaults"
        @save="(ids) => live.save('tiles', ids, defaults)"
      />
    </PanelCard>
    <TunePanel />
  </div>
</template>
