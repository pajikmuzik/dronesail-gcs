<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { FolderOpen } from '@lucide/vue'
import { AppButton, StateView } from '@/ui'
import { useLogsStore } from '@/stores/logs'
import { useLogViewStore } from '@/stores/logView'
import { dateTime, fileSize } from '@/features/logs/logText'
import SettingsCard from '../shared/SettingsCard.vue'
import { useLogOpener } from './useLogOpener'

/** Downloaded logs and telemetry recordings on this computer, newest first. */
const { t } = useI18n()
const logs = useLogsStore()
const view = useLogViewStore()
const { openingFile, open, pick } = useLogOpener('saved')

/** The page already has the title; this says how much there is. */
const heading = computed(() => {
  const count = logs.saved?.length ?? 0
  return count > 0 ? t('logs.saved.count', { count }, count) : t('logs.saved.stored')
})

onMounted(() => void logs.refreshSaved())
</script>

<template>
  <SettingsCard :title="heading" :description="t('logs.saved.folder')">
    <template #actions>
      <AppButton :disabled="view.opening" data-testid="logs-open-file" @click="pick">
        <template #icon><FolderOpen class="size-4" aria-hidden="true" /></template>
        {{ t('logs.saved.openFile') }}
      </AppButton>
    </template>

    <StateView
      v-if="logs.savedError"
      kind="error"
      :title="t('logs.saved.failedTitle')"
      :description="logs.savedError"
    />
    <StateView
      v-else-if="logs.saved?.length === 0"
      :title="t('logs.saved.emptyTitle')"
      :description="t('logs.saved.empty')"
    />
    <table v-else-if="logs.saved" class="w-full table-fixed border-collapse text-body-sm">
      <thead>
        <tr class="border-b border-line text-left text-label text-fg-muted">
          <th scope="col" class="pb-2 font-medium">{{ t('logs.saved.column.file') }}</th>
          <th scope="col" class="w-24 pb-2 font-medium">{{ t('logs.saved.column.kind') }}</th>
          <th scope="col" class="w-36 pb-2 font-medium">{{ t('logs.saved.column.date') }}</th>
          <th scope="col" class="w-24 pb-2 text-right font-medium">{{ t('logs.saved.column.size') }}</th>
          <td class="w-32"></td>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="file in logs.saved"
          :key="`${file.format}/${file.file_name}`"
          class="h-14 border-b border-line last:border-b-0"
          :data-testid="`saved-log-${file.file_name}`"
        >
          <!-- The end of the name tells logs apart, so it wraps instead of being cut. -->
          <th scope="row" class="pr-4 text-left leading-snug font-medium [overflow-wrap:anywhere]">
            {{ file.file_name }}
          </th>
          <td class="text-fg-muted">{{ t(`logs.saved.kind.${file.format}`) }}</td>
          <td class="tabular">{{ dateTime(file.modified_unix_ms) }}</td>
          <td class="tabular text-right">{{ fileSize(file.size_bytes) }}</td>
          <td class="text-right">
            <AppButton
              class="w-28"
              :aria-label="t('logs.saved.openLog', { file: file.file_name })"
              :loading="openingFile === file.file_name"
              @click="open(file)"
            >
              {{ t('logs.saved.open') }}
            </AppButton>
          </td>
        </tr>
      </tbody>
    </table>
  </SettingsCard>
</template>
