<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Unplug } from '@lucide/vue'
import { IconButton, StatusPill } from '@/ui'
import type { LinkInfo, VehicleInfo } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'
import { LINK_STATE_TONE, formatRate, vehicleClassKey } from './linkText'

/** One active link: state, the vehicles heard on it, traffic and radio. */
const props = defineProps<{ link: LinkInfo; vehicles: readonly VehicleInfo[] }>()
const emit = defineEmits<{ disconnect: [id: number] }>()
const { t } = useI18n()

/** Data older than this is called out next to the stats. */
const QUIET_AFTER_MS = 1500

const linkVehicles = computed(() =>
  props.vehicles.filter((v) => props.link.vehicle_sysids.includes(v.system_id)),
)

const stats = computed(() => props.link.stats)
const quality = computed(() =>
  stats.value.quality_pct === null ? '—' : `${Math.round(stats.value.quality_pct)} %`,
)
const quietFor = computed(() => {
  const age = stats.value.last_rx_age_ms
  return age !== null && age >= QUIET_AFTER_MS ? (age / 1000).toFixed(1) : null
})
const retryIn = computed(() =>
  props.link.retry_in_ms === null ? null : (props.link.retry_in_ms / 1000).toFixed(1),
)
const radio = computed(() => stats.value.radio)
/** Set when this link goes to a simulator the GCS started. */
const simulator = computed(() => useGcsStore().sitlForLink(props.link.id))
</script>

<template>
  <article class="flex flex-col gap-2 rounded-md bg-surface-2 p-3" :data-testid="`link-${link.id}`">
    <header class="flex items-center gap-2">
      <div class="flex min-w-0 flex-1 flex-col">
        <span class="truncate text-body-sm font-semibold">{{ link.name }}</span>
        <span v-if="link.stream_profile === 'low_bandwidth'" class="text-label text-fg-subtle">
          {{ t('connect.lowBandwidthShort') }}
        </span>
      </div>
      <StatusPill :label="t(`connect.state.${link.state}`)" :tone="LINK_STATE_TONE[link.state]" />
      <IconButton :label="t('connect.disconnect')" @click="emit('disconnect', link.id)">
        <Unplug class="size-4" aria-hidden="true" />
      </IconButton>
    </header>

    <ul v-if="linkVehicles.length" class="m-0 flex list-none flex-col gap-1 p-0">
      <li
        v-for="vehicle in linkVehicles"
        :key="vehicle.system_id"
        class="flex flex-wrap items-baseline gap-x-2 text-body-sm"
        :class="{ 'text-fg-subtle': vehicle.stale }"
      >
        <span class="font-medium">{{ t(vehicleClassKey(vehicle.class)) }}</span>
        <span class="font-mono">{{ vehicle.mode_name ?? '—' }}</span>
        <span :class="vehicle.armed ? 'font-semibold text-bad' : 'text-fg-muted'">
          {{ vehicle.armed ? t('vehicle.armed') : t('vehicle.disarmed') }}
        </span>
        <span class="text-label text-fg-subtle">
          {{ t('vehicle.systemId', { id: vehicle.system_id }) }}
          <template v-if="vehicle.firmware_version"> · {{ vehicle.firmware_version }}</template>
        </span>
      </li>
    </ul>

    <dl class="m-0 grid grid-cols-3 gap-x-3 text-label">
      <div>
        <dt class="text-fg-subtle">{{ t('connect.stats.quality') }}</dt>
        <dd class="m-0 font-mono tabular-nums">{{ quality }}</dd>
      </div>
      <div>
        <dt class="text-fg-subtle">{{ t('connect.stats.received') }}</dt>
        <dd class="m-0 font-mono tabular-nums">{{ formatRate(stats.rx_bytes_per_s) }}</dd>
      </div>
      <div v-if="radio">
        <dt class="text-fg-subtle">{{ t('connect.stats.rssi') }}</dt>
        <dd class="m-0 font-mono tabular-nums">
          {{ radio.rssi_raw ?? '—' }} / {{ radio.remote_rssi_raw ?? '—' }}
        </dd>
      </div>
      <div v-else>
        <dt class="text-fg-subtle">{{ t('connect.stats.sent') }}</dt>
        <dd class="m-0 font-mono tabular-nums">{{ formatRate(stats.tx_bytes_per_s) }}</dd>
      </div>
    </dl>

    <p v-if="simulator" class="m-0 text-label text-fg-muted" data-testid="link-simulator">
      {{ t('connect.sitlOwned', { port: simulator.tcp_port }) }}
    </p>
    <p v-if="quietFor && link.state !== 'reconnecting'" class="m-0 text-label text-warn">
      {{ t('connect.quietFor', { seconds: quietFor }) }}
    </p>
    <p v-if="link.error || retryIn" class="m-0 flex flex-wrap gap-x-1 text-label text-fg-muted" role="status">
      <span v-if="retryIn">{{ t('connect.retryIn', { seconds: retryIn }) }}</span>
      <span v-if="link.error" class="text-bad">{{ link.error }}</span>
    </p>
  </article>
</template>
