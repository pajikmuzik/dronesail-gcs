<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { PanelCard } from '@/ui'
import Hud from '@/features/live/Hud.vue'
import FrameTypePage from '../fc/FrameTypePage.vue'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import SetupStep from './SetupStep.vue'

/** Step 1: frame class and type, and how the board is mounted, checked on the live horizon. */
const { t } = useI18n()
</script>

<template>
  <SetupStep step="frame">
    <FrameTypePage />
    <SettingsCard
      :title="t('firstSetup.orientation.title')"
      :description="t('firstSetup.orientation.description')"
    >
      <ParamField name="AHRS_ORIENTATION" />
      <div class="grid items-center gap-5 md:grid-cols-[22rem_minmax(0,1fr)]">
        <PanelCard class="h-60 p-1.5"><Hud /></PanelCard>
        <ul class="m-0 flex list-disc flex-col gap-2 pl-5 text-body-sm">
          <li v-for="n in 4" :key="n">{{ t(`firstSetup.orientation.look${n}`) }}</li>
        </ul>
      </div>
    </SettingsCard>
  </SetupStep>
</template>
