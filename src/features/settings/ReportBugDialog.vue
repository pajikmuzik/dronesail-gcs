<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { ExternalLink, FolderOpen } from '@lucide/vue'
import { AppButton, AppDialog } from '@/ui'
import { useToastStore } from '@/ui/toasts'
import { openLogFolder, openReportPage } from '@/services/supportApi'
import { errorMessage } from '@/services/settingsApi'
import { version } from '../../../package.json'

/**
 * Leads to the public page for bug reports. The app sends nothing by itself:
 * the user writes the report and decides which files go with it (ADR 0031).
 */
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()

async function run(action: () => Promise<void>, failed: string) {
  try {
    await action()
  } catch (error) {
    useToastStore().push({ tone: 'bad', title: t(failed), description: errorMessage(error) })
  }
}
</script>

<template>
  <AppDialog v-model:open="open" :title="t('report.title')" :description="t('report.intro')">
    <div class="flex flex-col gap-3 text-body-sm" data-testid="report-bug">
      <p class="m-0">{{ t('report.write') }}</p>
      <p class="m-0">
        <span class="text-fg-muted">{{ t('report.version') }}</span>
        <span class="ml-2 select-text">{{ version }}</span>
      </p>
      <p class="m-0 rounded-sm bg-surface-2 p-3">{{ t('report.privacy') }}</p>
      <p class="m-0">{{ t('report.help') }}</p>
    </div>
    <template #footer>
      <AppButton data-testid="open-log-folder" @click="run(openLogFolder, 'report.logsFailed')">
        <FolderOpen class="size-4" aria-hidden="true" />
        {{ t('report.logs') }}
      </AppButton>
      <AppButton
        variant="primary"
        data-testid="open-report-page"
        @click="run(openReportPage, 'report.pageFailed')"
      >
        <ExternalLink class="size-4" aria-hidden="true" />
        {{ t('report.page') }}
      </AppButton>
    </template>
  </AppDialog>
</template>
