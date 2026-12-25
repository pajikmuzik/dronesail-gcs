<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import ArmingChecksCard from '../setup/ArmingChecksCard.vue'
import PrearmPage from '../setup/PrearmPage.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import SetupStep from './SetupStep.vue'

/** Step 9: ArduPilot's own checks, then what to do before and in the first hover. */
const { t } = useI18n()
const BEFORE = 5
const HOVER = 4
</script>

<template>
  <SetupStep step="ready">
    <PrearmPage />
    <ArmingChecksCard />
    <SettingsCard :title="t('firstSetup.hover.title')" :description="t('firstSetup.hover.description')">
      <div class="grid gap-x-8 gap-y-4 xl:grid-cols-2">
        <section>
          <h3 class="m-0 mb-2 text-body-sm font-semibold">{{ t('firstSetup.hover.before') }}</h3>
          <ul class="m-0 flex list-disc flex-col gap-1.5 pl-5 text-body-sm">
            <li v-for="n in BEFORE" :key="n">{{ t(`firstSetup.hover.before${n}`) }}</li>
          </ul>
        </section>
        <section>
          <h3 class="m-0 mb-2 text-body-sm font-semibold">{{ t('firstSetup.hover.flight') }}</h3>
          <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-5 text-body-sm">
            <li v-for="n in HOVER" :key="n">{{ t(`firstSetup.hover.flight${n}`) }}</li>
          </ol>
        </section>
      </div>
    </SettingsCard>
  </SetupStep>
</template>
