<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Construction } from '@lucide/vue'
import { StateView } from '@/ui'
import SettingsPageHeader from './SettingsPageHeader.vue'

/** Empty category page until its milestone fills it. */
defineProps<{ title: string; description: string; milestone: string }>()
const { t } = useI18n()
</script>

<template>
  <div class="flex flex-col gap-6">
    <SettingsPageHeader :title="title" :description="description" />
    <StateView
      :title="t('settings.placeholderTitle')"
      :description="t('settings.placeholderDescription', { milestone })"
    >
      <template #icon><Construction class="size-6 text-fg-subtle" aria-hidden="true" /></template>
    </StateView>
  </div>
</template>
