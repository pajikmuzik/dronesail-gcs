<script setup lang="ts">
import { computed, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RefreshCw } from '@lucide/vue'
import { AppButton, StateView } from '@/ui'
import { useParamsStore } from '@/stores/params'
import SettingsCard from './SettingsCard.vue'

/**
 * Shows its content once the active vehicle's parameters are read; until then
 * one card says why not (no vehicle, reading, failed with a retry). The list
 * is read on first use, as on the Parameters page.
 */
const { t } = useI18n()
const params = useParamsStore()

onMounted(() => params.ensureLoaded())
// Again for another vehicle, when a stale vehicle is heard from again, or
// when the list went out of date (a reboot, a sensor turned on); in flight
// that waits for the landing.
watch(
  [
    () => params.vehicle?.system_id,
    () => params.vehicle?.stale,
    () => params.vehicle?.armed,
    () => params.outdated,
  ],
  () => params.ensureLoaded(),
)

const state = computed(() => {
  if (!params.vehicle) return 'noVehicle'
  if (params.current) return 'ready'
  if (params.busy) return 'reading'
  // The core has a list (`param_revision` set) but fetching it here failed.
  return params.lastError || params.refreshFailed ? 'failed' : 'reading'
})
const progress = computed(() => {
  const tr = params.transfer
  return tr && tr.total ? Math.min(99, Math.round((tr.done / tr.total) * 100)) : null
})
</script>

<template>
  <slot v-if="state === 'ready'" />
  <SettingsCard v-else :data-testid="`params-ready-${state}`">
    <StateView
      v-if="state === 'noVehicle'"
      :title="t('setup.noVehicleTitle')"
      :description="t('fc.state.noVehicle')"
    />
    <StateView
      v-else-if="state === 'reading'"
      :title="t('fc.state.reading')"
      :description="progress === null ? t('fc.state.readingHint') : t('fc.state.progress', { pct: progress })"
    />
    <StateView
      v-else
      :title="t('fc.state.failed')"
      :description="params.lastError ? params.errorText(params.lastError) : t('fc.state.failedHint')"
    >
      <AppButton data-testid="params-ready-retry" @click="params.download()">
        <template #icon><RefreshCw class="size-4" aria-hidden="true" /></template>
        {{ t('fc.state.retry') }}
      </AppButton>
    </StateView>
  </SettingsCard>
</template>
