<script setup lang="ts">
import { computed, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, AppDialog } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

/**
 * What the pilot has to know before using the app (ADR 0031). It opens by
 * itself at every start until "I understand" is pressed, before the first-run
 * guide, and again from Preferences. It would cover the emergency stop, so it
 * never opens while a vehicle is armed and closes at once when one arms.
 */
const { t } = useI18n()
const ui = useUiStore()
const gcs = useGcsStore()
const settings = useSettingsStore()

const POINTS = ['alpha', 'pilot', 'radio', 'propellers'] as const

const accepted = computed(() => settings.settings.safety_notice_accepted)
const armed = computed(() => gcs.vehicles.some((v) => v.armed))
const open = computed({
  get: () => ui.safetyOpen && !armed.value,
  set: (value) => (ui.safetyOpen = value),
})
watch(armed, (value) => {
  if (value) ui.safetyOpen = false
})
onMounted(() => {
  if (settings.loaded && !accepted.value && !armed.value) ui.safetyOpen = true
})

function understand() {
  ui.safetyOpen = false
  if (!accepted.value) void settings.update({ safety_notice_accepted: true })
}
</script>

<template>
  <AppDialog v-model:open="open" width="lg" :title="t('safety.title')" :required="!accepted">
    <div class="flex flex-col gap-4 text-body-sm" data-testid="safety-notice">
      <ul class="m-0 flex list-disc flex-col gap-2 pl-5">
        <li v-for="point in POINTS" :key="point">{{ t(`safety.${point}`) }}</li>
      </ul>
      <p class="m-0">{{ t('safety.warranty') }}</p>
      <p class="m-0">{{ t('safety.liability') }}</p>
    </div>
    <template #footer>
      <AppButton variant="primary" data-testid="safety-understand" @click="understand">
        {{ accepted ? t('common.close') : t('safety.understand') }}
      </AppButton>
    </template>
  </AppDialog>
</template>
