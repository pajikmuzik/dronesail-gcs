<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { StateView } from '@/ui'
import SettingsCard from '../shared/SettingsCard.vue'

/** Says why the guide has no steps for this vehicle. */
defineProps<{ reason: 'notCopter' | 'helicopter' }>()
const { t } = useI18n()
</script>

<template>
  <SettingsCard :data-testid="`first-setup-${reason}`">
    <StateView :title="t(`firstSetup.${reason}.title`)" :description="t(`firstSetup.${reason}.text`)" />
  </SettingsCard>
</template>
