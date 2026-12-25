<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Trash2 } from '@lucide/vue'
import { AppButton, IconButton } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'

/** Saved connections: one click connects, the bin forgets one. */
const { t } = useI18n()
const gcs = useGcsStore()
const settings = useSettingsStore()

const savedLinks = computed(() => settings.settings.saved_links)
</script>

<template>
  <section class="flex flex-col gap-1">
    <h3 class="m-0 text-label font-semibold text-fg-muted">{{ t('connect.savedProfiles') }}</h3>
    <ul v-if="savedLinks.length" class="m-0 flex list-none flex-col gap-1 p-0">
      <li v-for="saved in savedLinks" :key="saved.name" class="flex items-center gap-2">
        <AppButton variant="ghost" class="flex-1 !justify-start" @click="gcs.openLink(saved.request)">
          {{ saved.name }}
        </AppButton>
        <IconButton :label="t('connect.forget', { name: saved.name })" @click="gcs.forgetLink(saved.name)">
          <Trash2 class="size-4" aria-hidden="true" />
        </IconButton>
      </li>
    </ul>
    <p v-else class="m-0 text-body-sm text-fg-subtle">{{ t('connect.noProfilesHint') }}</p>
  </section>
</template>
