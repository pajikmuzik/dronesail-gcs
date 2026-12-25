<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Unplug } from '@lucide/vue'

/**
 * "Link lost" on a page with live values: takes the place of the reboot notice
 * in the title row, so nothing below moves.
 */
defineProps<{ lost: boolean }>()
const { t } = useI18n()
</script>

<template>
  <!-- The live region is always there, so screen readers announce the notice. -->
  <div role="status" class="flex min-w-0 justify-end">
    <div
      v-if="lost"
      class="flex h-hit min-w-0 items-center gap-3 overflow-hidden rounded-md bg-warn-soft px-3"
      data-testid="link-lost"
    >
      <Unplug class="size-4 shrink-0 text-warn" aria-hidden="true" />
      <p class="m-0 flex min-w-0 flex-col text-body-sm leading-tight">
        <span class="truncate font-semibold">{{ t('settings.linkLost.title') }}</span>
        <span class="truncate text-caption text-fg-muted">{{ t('settings.linkLost.detail') }}</span>
      </p>
    </div>
  </div>
</template>
