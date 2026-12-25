<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { TriangleAlert } from '@lucide/vue'
import { useGcsStore } from '@/stores/gcs'
import type { GcsWarning } from '@/services/gcsApi'

/** Problems the core found on the links (duplicate GCS id, stream fallback). */
const { t } = useI18n()
const gcs = useGcsStore()

function linkName(id: number): string {
  return gcs.links.find((l) => l.id === id)?.name ?? `#${id}`
}

function warningText(warning: GcsWarning): string {
  const params = { link: linkName(warning.link), id: warning.system_id }
  return warning.kind === 'duplicate_gcs_system_id'
    ? t('connect.warnings.duplicateGcs', params)
    : t('connect.warnings.streamFallback', params)
}
</script>

<template>
  <div
    v-for="warning in gcs.warnings"
    :key="`${warning.kind}-${warning.link}-${warning.system_id}`"
    class="flex items-start gap-2 rounded-sm bg-warn-soft px-3 py-2 text-body-sm text-warn"
    role="alert"
  >
    <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
    <span>{{ warningText(warning) }}</span>
  </div>
</template>
