<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppPopover } from '@/ui'
import { useUiStore } from '@/stores/ui'
import { useGcsStore, type ConnectionSummary } from '@/stores/gcs'
import ConnectPopover from './ConnectPopover.vue'
import { vehicleClassKey } from './linkText'

/**
 * The dock's central button. With no link it reads "Connect"; otherwise it
 * shows the vehicle, its mode, armed state, link quality and a status dot,
 * and opens the same popover for link management.
 */
const { t } = useI18n()
const ui = useUiStore()
const gcs = useGcsStore()

const DOT_CLASS: Record<ConnectionSummary, string> = {
  none: 'bg-white/50 ring-2 ring-white/80',
  connecting: 'bg-accent animate-pulse',
  connected: 'bg-ok',
  degraded: 'bg-warn',
  lost: 'bg-bad animate-pulse',
}

const vehicle = computed(() => gcs.activeVehicle)

const label = computed(() => {
  if (gcs.summary === 'none') return t('dock.connect')
  if (gcs.summary === 'lost') return t('dock.linkLost')
  if (vehicle.value) return t(vehicleClassKey(vehicle.value.class))
  return gcs.summary === 'connecting' ? t('dock.connecting') : t('dock.waitingForVehicle')
})

/** Best quality among connected links: the vehicle is as reachable as its best link. */
const quality = computed(() => {
  const values = gcs.links
    .filter((l) => l.state === 'connected')
    .map((l) => l.stats.quality_pct)
    .filter((q): q is number => q !== null)
  return values.length ? Math.round(Math.max(...values)) : null
})
</script>

<template>
  <AppPopover v-model:open="ui.connectOpen" side="top" :label="t('connect.title')">
    <template #trigger>
      <button
        type="button"
        class="inline-flex min-h-hit items-center gap-2.5 rounded-pill px-6 text-body-sm font-semibold transition-colors duration-[var(--dur-fast)]"
        :class="
          gcs.summary === 'none'
            ? 'bg-accent text-on-accent hover:bg-accent-hover'
            : 'bg-surface-2 text-fg shadow-[inset_0_0_0_1px_var(--line)] hover:bg-surface-3'
        "
        aria-keyshortcuts="C"
        :title="`${t('dock.connect')} (C)`"
        data-testid="connect-button"
      >
        <span class="size-2 rounded-full" :class="DOT_CLASS[gcs.summary]" aria-hidden="true" />
        <span>{{ label }}</span>
        <template v-if="vehicle && gcs.summary !== 'none'">
          <span class="font-mono font-medium text-fg-muted" :class="{ 'opacity-60': vehicle.stale }">
            {{ vehicle.mode_name ?? '—' }}
          </span>
          <span v-if="vehicle.armed" class="rounded-sm bg-bad px-1.5 text-label font-bold text-on-bad">
            {{ t('vehicle.armed') }}
          </span>
          <span v-if="quality !== null" class="font-mono text-label font-medium tabular-nums text-fg-subtle">
            {{ quality }}%
          </span>
        </template>
      </button>
    </template>
    <ConnectPopover />
  </AppPopover>
</template>
