<script setup lang="ts">
import { computed, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Download, RefreshCw, X } from '@lucide/vue'
import { AppButton, IconButton, ProgressBar, StateView } from '@/ui'
import { useLogsStore } from '@/stores/logs'
import { dateTime, fileSize, logTime } from '@/features/logs/logText'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { useLogOpener } from './useLogOpener'

/**
 * Logs stored on the vehicle, newest first. ArduPilot answers log requests
 * only while disarmed (`handle_log_message`), so an armed vehicle gets a
 * note instead of a request that would never be answered.
 */
const { t } = useI18n()
const logs = useLogsStore()
const { openingFile, open } = useLogOpener('vehicle')

const armed = computed(() => logs.vehicle?.armed ?? false)
const stale = computed(() => logs.vehicle?.stale ?? false)
const readable = computed(() => logs.vehicle !== null && !armed.value && !stale.value)
const transfer = computed(() => logs.vehicle?.log_transfer ?? null)

onMounted(() => void logs.refreshSaved())
// Again after landing: the flight has just added a log.
// One getter per value: a getter that returns an array returns a new one each
// time, so the watcher would run on every telemetry update.
watch(
  [() => logs.vehicle?.system_id, readable],
  ([, ready]) => {
    if (ready) void logs.refreshVehicle()
  },
  { immediate: true },
)

const readingText = computed(() => {
  const now = transfer.value
  return now && now.log_id === null && now.total !== null
    ? t('logs.vehicle.readingCount', { done: now.done, total: now.total })
    : t('logs.vehicle.reading')
})

const rows = computed(() =>
  (logs.vehicleList ?? []).map((entry) => {
    const id = entry.log.id
    const state = logs.downloadState(id)
    const now = state === 'running' && transfer.value?.log_id === id ? transfer.value : null
    const total = now?.total ?? entry.log.size_bytes
    const left = now?.bytes_per_s ? (total - now.done) / now.bytes_per_s : null
    return {
      entry,
      id,
      state,
      saved: logs.savedCopy(entry),
      percent: now && total > 0 ? Math.min(100, (now.done / total) * 100) : 0,
      progress: t('logs.vehicle.progress', { done: fileSize(now?.done ?? 0), total: fileSize(total) }),
      left:
        left === null ? t('logs.vehicle.estimating') : t('logs.vehicle.timeLeft', { time: logTime(left) }),
    }
  }),
)
/** The page already has the title; this says how much there is. */
const heading = computed(() =>
  rows.value.length > 0
    ? t('logs.vehicle.count', { count: rows.value.length }, rows.value.length)
    : t('logs.vehicle.stored'),
)
const canRefresh = computed(() => readable.value && !logs.listing && logs.queue.length === 0)
</script>

<template>
  <SettingsCard v-if="!logs.vehicle">
    <StateView :title="t('logs.vehicle.noVehicleTitle')" :description="t('logs.vehicle.noVehicle')" />
  </SettingsCard>
  <template v-else>
    <WarningNote v-if="armed" :title="t('logs.vehicle.armedTitle')" data-testid="logs-armed">
      {{ t('logs.vehicle.armed') }}
    </WarningNote>
    <SettingsCard :title="heading">
      <template #actions>
        <span v-if="logs.listing" class="tabular text-body-sm text-fg-muted" role="status">{{
          readingText
        }}</span>
        <AppButton :disabled="!canRefresh" data-testid="logs-refresh" @click="logs.refreshVehicle()">
          <template #icon>
            <RefreshCw class="size-4" :class="{ 'animate-spin': logs.listing }" aria-hidden="true" />
          </template>
          {{ t('logs.vehicle.refresh') }}
        </AppButton>
      </template>

      <StateView
        v-if="logs.listError"
        kind="error"
        :title="t('logs.vehicle.failedTitle')"
        :description="logs.listError"
        data-testid="logs-list-error"
      />
      <StateView
        v-else-if="!logs.vehicleList && stale"
        :title="t('logs.vehicle.failedTitle')"
        :description="t('logs.vehicle.stale')"
      />
      <StateView v-else-if="!logs.vehicleList && logs.listing" kind="loading" :title="readingText" />
      <StateView
        v-else-if="rows.length === 0 && logs.vehicleList"
        :title="t('logs.vehicle.emptyTitle')"
        :description="t('logs.vehicle.empty')"
      />

      <table v-if="rows.length > 0" class="w-full table-fixed border-collapse text-body-sm">
        <thead>
          <tr class="border-b border-line text-left text-label text-fg-muted">
            <th scope="col" class="w-24 pb-2 font-medium">{{ t('logs.vehicle.column.log') }}</th>
            <th scope="col" class="pb-2 font-medium">{{ t('logs.vehicle.column.date') }}</th>
            <th scope="col" class="w-24 pb-2 text-right font-medium">{{ t('logs.vehicle.column.size') }}</th>
            <td class="w-72"></td>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in rows"
            :key="row.id"
            class="h-14 border-b border-line last:border-b-0"
            :data-testid="`vehicle-log-${row.id}`"
          >
            <th scope="row" class="tabular text-left font-medium">
              {{ t('logs.vehicle.name', { id: row.id }) }}
            </th>
            <td class="tabular truncate" :class="{ 'text-fg-subtle': row.entry.log.time_utc_s === null }">
              {{
                row.entry.log.time_utc_s === null
                  ? t('logs.vehicle.noDate')
                  : dateTime(row.entry.log.time_utc_s * 1000)
              }}
            </td>
            <td class="tabular text-right">{{ fileSize(row.entry.log.size_bytes) }}</td>
            <td class="pl-6">
              <div class="flex items-center justify-end gap-2">
                <template v-if="row.state === 'running'">
                  <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                    <div class="tabular flex justify-between gap-2 text-caption text-fg-muted">
                      <span class="truncate">{{ row.progress }}</span>
                      <span class="shrink-0">{{ row.left }}</span>
                    </div>
                    <ProgressBar :percent="row.percent" :label="t('logs.vehicle.name', { id: row.id })" />
                  </div>
                </template>
                <span v-else-if="row.state === 'waiting'" class="text-fg-muted">
                  {{ t('logs.vehicle.waiting') }}
                </span>
                <IconButton
                  v-if="row.state"
                  :label="t('logs.vehicle.cancel', { id: row.id })"
                  :data-testid="`vehicle-log-cancel-${row.id}`"
                  @click="logs.cancel(row.id)"
                >
                  <X class="size-4" aria-hidden="true" />
                </IconButton>
                <AppButton
                  v-else-if="row.saved"
                  class="w-32"
                  :aria-label="t('logs.vehicle.openLog', { id: row.id })"
                  :loading="openingFile === row.saved.file_name"
                  :data-testid="`vehicle-log-open-${row.id}`"
                  @click="open(row.saved)"
                >
                  {{ t('logs.vehicle.open') }}
                </AppButton>
                <AppButton
                  v-else
                  class="w-32"
                  :aria-label="t('logs.vehicle.downloadLog', { id: row.id })"
                  :disabled="!readable"
                  :data-testid="`vehicle-log-download-${row.id}`"
                  @click="logs.download(row.entry)"
                >
                  <template #icon><Download class="size-4" aria-hidden="true" /></template>
                  {{ t('logs.vehicle.download') }}
                </AppButton>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </SettingsCard>
  </template>
</template>
