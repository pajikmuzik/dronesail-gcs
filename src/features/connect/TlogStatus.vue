<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { CircleDot } from '@lucide/vue'
import { useGcsStore } from '@/stores/gcs'
import { formatBytes } from './linkText'

/** "Recording telemetry log (3.2 MB)" while a session is being recorded. */
const { t } = useI18n()
const gcs = useGcsStore()
</script>

<template>
  <p v-if="gcs.tlog" class="m-0 flex items-center gap-1.5 text-label text-fg-subtle" :title="gcs.tlog.path">
    <CircleDot class="size-3.5 text-bad" aria-hidden="true" />
    {{ t('connect.recording', { size: formatBytes(gcs.tlog.bytes) }) }}
  </p>
</template>
