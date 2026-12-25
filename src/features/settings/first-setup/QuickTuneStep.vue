<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useQuickTuneStore } from '@/stores/quicktune'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import QuickTuneInstallCard from './QuickTuneInstallCard.vue'
import QuickTuneSwitchCard from './QuickTuneSwitchCard.vue'
import SetupStep from './SetupStep.vue'
import TuneCompareCard from './TuneCompareCard.vue'
import { canHoldPosition } from './quicktune'
import { useFirstSetup } from './useFirstSetup'

/** Step 10: ArduPilot's QuickTune script, its switch and how to fly the tune. */
const { t } = useI18n()
const store = useQuickTuneStore()
// Resolves names older firmware has, such as GPS_TYPE.
const { param } = useFirstSetup()

const possible = computed(() => param('SCR_ENABLE') !== null && canHoldPosition(param))
const installed = computed(() => param('QUIK_ENABLE') !== null)
/** The script of 4.5 has no limit on the attitude error; 0 turns the limit off. */
const noAbort = computed(() => installed.value && !((param('QUIK_ANGLE_MAX') ?? 0) > 0))
const hasAutoTune = computed(() => param('AUTOTUNE_AXES') !== null)
const FLIGHT = 7
</script>

<template>
  <SetupStep step="quicktune">
    <SettingsCard
      v-if="!possible && !store.job?.running"
      :title="t('quicktune.other.title')"
      :description="t('quicktune.other.description')"
      data-testid="quicktune-other"
    >
      <ul class="m-0 flex list-disc flex-col gap-1.5 pl-5 text-body-sm">
        <li>{{ t(hasAutoTune ? 'quicktune.other.autotune' : 'quicktune.other.noAutotune') }}</li>
        <li>{{ t('quicktune.other.hand') }}</li>
        <li v-if="param('SCR_ENABLE') === null">{{ t('quicktune.other.custom') }}</li>
      </ul>
    </SettingsCard>
    <template v-else>
      <QuickTuneInstallCard />
      <QuickTuneSwitchCard v-if="installed" />
      <WarningNote v-if="noAbort" :title="t('quicktune.noAbortTitle')" data-testid="quicktune-no-abort">
        {{ t('quicktune.noAbort') }}
      </WarningNote>
      <SettingsCard :title="t('quicktune.fly.title')" :description="t('quicktune.fly.description')">
        <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-5 text-body-sm">
          <li v-for="n in FLIGHT" :key="n">{{ t(`quicktune.fly.step${n}`) }}</li>
        </ol>
      </SettingsCard>
      <TuneCompareCard />
    </template>
  </SetupStep>
</template>
