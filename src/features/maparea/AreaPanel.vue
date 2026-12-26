<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Download } from '@lucide/vue'
import { AppButton, PanelCard, TextField } from '@/ui'
import { useLatest } from '@/features/logs/useLatest'
import { fileSize } from '@/features/logs/logText'
import { mapAreaEstimate, type MapEstimateResult } from '@/services/offlineMapsApi'
import { errorMessage } from '@/services/settingsApi'
import { useOfflineMapsStore } from '@/stores/offlineMaps'
import { mapPreferencesRoute } from './areaRoute'
import { mapErrorText } from './mapText'
import { useGroundText } from './useGroundText'

/** What the frame on the map would download: its size, a name and the start. */
const { t } = useI18n()
const router = useRouter()
const offline = useOfflineMapsStore()
const groundText = useGroundText()

const name = ref(t('offlineMaps.area.defaultName', { n: offline.maps.areas.length + 1 }))
const nameError = computed(() => (name.value.trim() ? undefined : t('offlineMaps.area.nameRequired')))

/** Of the frame as it is now; `null` while it is being measured. */
const result = shallowRef<MapEstimateResult | null>(null)
const estimate = computed(() => (result.value?.outcome === 'done' ? result.value.estimate : null))
const problem = computed(() => {
  if (offline.downloading) return t('offlineMaps.error.busy')
  const error = result.value?.outcome === 'failed' ? result.value.error : estimate.value?.problem
  return error ? mapErrorText(error) : null
})

const ground = computed(() => (offline.frame ? groundText(offline.frame) : '—'))

/** The map often moves in several steps; ask when it has come to rest. */
const REST_MS = 400
/** Without a connection, ask again this often. */
const RETRY_MS = 5000
let timer: ReturnType<typeof setTimeout> | undefined
let gone = false

const measure = useLatest(async () => {
  const bounds = offline.frame
  if (!bounds) return
  let answer: MapEstimateResult
  try {
    answer = await mapAreaEstimate(bounds)
  } catch (error) {
    answer = { outcome: 'failed', error: { kind: 'file', message: errorMessage(error) } }
  }
  if (offline.frame !== bounds) return
  result.value = answer
  if (!gone && answer.outcome === 'failed' && answer.error.kind === 'network')
    timer = setTimeout(() => void measure(), RETRY_MS)
})

function later() {
  clearTimeout(timer)
  result.value = null
  timer = setTimeout(() => void measure(), REST_MS)
}
watch(() => offline.frame, later, { immediate: true })
onBeforeUnmount(() => {
  gone = true
  clearTimeout(timer)
})

const ready = computed(() => estimate.value !== null && problem.value === null && !nameError.value)
const starting = ref(false)
async function start() {
  if (!ready.value || !offline.frame || starting.value) return
  starting.value = true
  const started = await offline.download(name.value.trim(), offline.frame)
  starting.value = false
  if (started) void router.push(mapPreferencesRoute)
}
</script>

<template>
  <div class="above-dock scroll-y flex h-full min-h-0 flex-col gap-3" data-testid="area-panel">
    <PanelCard :title="t('offlineMaps.area.title')">
      <p class="m-0 px-1 text-body-sm text-fg-muted">{{ t('offlineMaps.area.hint') }}</p>
      <TextField
        v-model="name"
        class="px-1"
        :label="t('offlineMaps.area.name')"
        :error="nameError"
        data-testid="area-name"
      />
      <dl class="tabular m-0 flex flex-col px-1 text-body-sm">
        <div class="flex min-h-9 items-center justify-between gap-3 border-b border-line">
          <dt class="text-fg-muted">{{ t('offlineMaps.area.ground') }}</dt>
          <dd class="m-0 text-right font-medium">{{ ground }}</dd>
        </div>
        <div class="flex min-h-9 items-center justify-between gap-3 border-b border-line">
          <dt class="text-fg-muted">{{ t('offlineMaps.area.size') }}</dt>
          <dd class="m-0 text-right font-medium" data-testid="area-size">
            {{ result ? fileSize(estimate?.bytes ?? null) : t('offlineMaps.area.measuring') }}
          </dd>
        </div>
        <div class="flex min-h-9 items-center justify-between gap-3">
          <dt class="text-fg-muted">{{ t('offlineMaps.area.free') }}</dt>
          <dd class="m-0 text-right font-medium">{{ fileSize(estimate?.free_bytes ?? null) }}</dd>
        </div>
      </dl>
      <!-- Keeps its room, so the buttons don't move while the map does. -->
      <p class="m-0 min-h-16 px-1 text-body-sm text-warn" role="status" data-testid="area-problem">
        {{ problem }}
      </p>
      <div class="flex gap-2 px-1 pb-1">
        <AppButton class="flex-1" data-testid="area-cancel" @click="router.push(mapPreferencesRoute)">
          {{ t('common.cancel') }}
        </AppButton>
        <AppButton
          variant="primary"
          class="flex-1"
          :disabled="!ready"
          :loading="starting"
          data-testid="area-download"
          @click="start"
        >
          <template #icon><Download class="size-4" aria-hidden="true" /></template>
          {{ t('offlineMaps.area.download') }}
        </AppButton>
      </div>
    </PanelCard>
    <p class="m-0 px-4 text-caption text-fg-muted">{{ t('offlineMaps.area.about') }}</p>
  </div>
</template>
