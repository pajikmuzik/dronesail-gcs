<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { MapPlus, Trash2 } from '@lucide/vue'
import { AppButton, ConfirmDialog, IconButton, ProgressBar, StateView, TextField } from '@/ui'
import { dateTime, fileSize } from '@/features/logs/logText'
import { mapErrorText } from '@/features/maparea/mapText'
import { useGroundText } from '@/features/maparea/useGroundText'
import type { MapArea } from '@/services/offlineMapsApi'
import { useOfflineMapsStore } from '@/stores/offlineMaps'
import { useSettingsStore } from '@/stores/settings'
import SettingsCard from '../shared/SettingsCard.vue'

/** The downloaded areas, the running download, and where areas come from. */
const { t } = useI18n()
const router = useRouter()
const offline = useOfflineMapsStore()
const settings = useSettingsStore()
const ground = useGroundText()

onMounted(() => (offline.pageOpen = true))
onBeforeUnmount(() => (offline.pageOpen = false))

const download = computed(() => offline.maps.download)
const status = computed(() => {
  const d = download.value
  switch (d.state) {
    case 'idle':
      return { text: t('offlineMaps.idle'), detail: '', tone: 'text-fg-muted' }
    case 'running':
      return {
        text: t('offlineMaps.running', { name: d.name }),
        detail:
          d.total_bytes === null
            ? t('offlineMaps.preparing')
            : t('offlineMaps.progress', { done: fileSize(d.done_bytes), total: fileSize(d.total_bytes) }),
        tone: 'text-fg',
      }
    case 'done':
      return { text: t('offlineMaps.done', { name: d.name }), detail: '', tone: 'text-ok' }
    case 'cancelled':
      return { text: t('offlineMaps.cancelled', { name: d.name }), detail: '', tone: 'text-fg-muted' }
    case 'failed':
      return {
        text: t('offlineMaps.failed', { name: d.name }),
        detail: mapErrorText(d.error),
        tone: 'text-bad',
      }
    default:
      return d satisfies never
  }
})

// ---- delete -------------------------------------------------------------------
const doomed = shallowRef<MapArea | null>(null)
const deleteOpen = ref(false)
function ask(area: MapArea) {
  doomed.value = area
  deleteOpen.value = true
}
function remove() {
  if (doomed.value) void offline.remove(doomed.value.id)
}

// ---- where areas come from ----------------------------------------------------
const saved = computed(() => settings.settings.map_areas_url ?? '')
const address = ref(saved.value)
watch(saved, (value) => (address.value = value))
const addressError = computed(() => {
  const value = address.value.trim()
  return value === '' || /^https:\/\/[^/]/.test(value) ? undefined : t('offlineMaps.source.invalid')
})
const addressDirty = computed(() => address.value.trim() !== saved.value)
function saveAddress() {
  if (addressError.value) return
  void settings.update({ map_areas_url: address.value.trim() || null })
}
</script>

<template>
  <SettingsCard
    :title="t('offlineMaps.title')"
    :description="t('offlineMaps.description')"
    data-testid="offline-areas"
  >
    <template #actions>
      <AppButton
        :disabled="offline.downloading"
        data-testid="offline-add"
        @click="router.push({ name: 'map-area' })"
      >
        <template #icon><MapPlus class="size-4" aria-hidden="true" /></template>
        {{ t('offlineMaps.add') }}
      </AppButton>
    </template>

    <!-- Always there and always as tall, so the list doesn't move. -->
    <div
      class="flex h-16 items-center gap-4 rounded-sm bg-surface-2 px-4"
      role="status"
      data-testid="offline-status"
    >
      <div class="flex min-w-0 flex-1 flex-col gap-1.5">
        <div class="tabular flex items-baseline justify-between gap-4 text-body-sm">
          <span class="truncate font-medium" :class="status.tone">{{ status.text }}</span>
          <span v-if="offline.downloading" class="shrink-0 text-caption text-fg-muted">{{
            status.detail
          }}</span>
        </div>
        <ProgressBar
          v-if="offline.downloading"
          :percent="offline.percent"
          :label="t('offlineMaps.progressLabel')"
        />
        <p
          v-else-if="status.detail"
          class="m-0 line-clamp-1 text-caption text-fg-muted"
          :title="status.detail"
        >
          {{ status.detail }}
        </p>
      </div>
      <AppButton v-if="offline.downloading" data-testid="offline-cancel" @click="offline.cancel()">
        {{ t('common.cancel') }}
      </AppButton>
      <AppButton
        v-else-if="download.state !== 'idle'"
        variant="ghost"
        data-testid="offline-dismiss"
        @click="offline.dismiss()"
      >
        {{ t('common.dismiss') }}
      </AppButton>
    </div>

    <StateView
      v-if="offline.maps.areas.length === 0"
      :title="t('offlineMaps.emptyTitle')"
      :description="t('offlineMaps.empty')"
    />
    <table v-else class="tabular w-full table-fixed border-collapse text-body-sm">
      <thead>
        <tr class="border-b border-line text-left text-label text-fg-muted">
          <th scope="col" class="pb-2 font-medium">{{ t('offlineMaps.column.name') }}</th>
          <th scope="col" class="w-44 pb-2 font-medium">{{ t('offlineMaps.column.ground') }}</th>
          <th scope="col" class="w-40 pb-2 font-medium">{{ t('offlineMaps.column.date') }}</th>
          <th scope="col" class="w-20 pb-2 text-right font-medium">{{ t('offlineMaps.column.size') }}</th>
          <td class="w-16"></td>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="area in offline.maps.areas"
          :key="area.id"
          class="h-14 border-b border-line last:border-b-0"
          :data-testid="`offline-area-${area.id}`"
        >
          <th scope="row" class="pr-4 text-left leading-snug font-medium [overflow-wrap:anywhere]">
            {{ area.name }}
          </th>
          <td class="text-fg-muted">{{ ground(area.bounds) }}</td>
          <td>{{ dateTime(area.downloaded_unix_s === null ? null : area.downloaded_unix_s * 1000) }}</td>
          <td class="text-right">{{ fileSize(area.bytes) }}</td>
          <td class="text-right">
            <IconButton :label="t('offlineMaps.delete.label', { name: area.name })" @click="ask(area)">
              <Trash2 class="size-4" aria-hidden="true" />
            </IconButton>
          </td>
        </tr>
      </tbody>
    </table>

    <div class="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-2 border-t border-line pt-4">
      <TextField
        v-model="address"
        :label="t('offlineMaps.source.label')"
        :placeholder="t('offlineMaps.source.placeholder')"
        :hint="t('offlineMaps.source.hint')"
        :error="addressError"
        data-testid="offline-source"
      />
      <!-- Level with the field, below its label. -->
      <div class="mt-[1.4rem] flex gap-2">
        <AppButton :disabled="!addressDirty || !!addressError" @click="saveAddress">{{
          t('common.save')
        }}</AppButton>
        <AppButton variant="ghost" :disabled="!addressDirty" @click="address = saved">{{
          t('common.revert')
        }}</AppButton>
      </div>
    </div>

    <ConfirmDialog
      v-model:open="deleteOpen"
      :title="t('offlineMaps.delete.title', { name: doomed?.name ?? '' })"
      :description="t('offlineMaps.delete.description')"
      :confirm-label="t('offlineMaps.delete.confirm')"
      tone="danger"
      @confirm="remove"
    />
  </SettingsCard>
</template>
