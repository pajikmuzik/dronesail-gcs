<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import ReviewAndWrite from './ReviewAndWrite.vue'
import SetupStep from './SetupStep.vue'
import { FAILSAFES, FAILSAFE_OPTIONS, fliesOn, gcsEffect, landValues, radioEffect } from './failsafes'

/** Step 7: every failsafe lands, for the first flight. */
const { t } = useI18n()
const { param } = useSetupVehicle()
const wanted = computed(() => landValues(param))
const options = computed(() => param(FAILSAFE_OPTIONS))
const gcsActs = computed(() => gcsEffect(options.value))
/** The text of a table row: `FS_OPTIONS` can keep the drone flying whatever the failsafe says. */
const effect = (id: string) =>
  id === 'gcs' ? gcsActs.value : id === 'radio' ? radioEffect(options.value) : id
/** The battery failsafe needs a limit to act on. */
const noLimits = computed(() => param('BATT_FS_LOW_ACT') !== null && !param('BATT_LOW_VOLT'))
const NOTES = 3
</script>

<template>
  <SetupStep step="failsafes">
    <WarningNote :title="t(`firstSetup.failsafes.${gcsActs}Title`)" data-testid="failsafes-gcs">
      {{ t(`firstSetup.failsafes.${gcsActs}`) }}
      <!-- With other options set, the review offers to clear those first. -->
      <template v-if="gcsActs === 'gcsAuto' && !fliesOn(options)">
        {{ t('firstSetup.failsafes.gcsAutoTick') }}
      </template>
    </WarningNote>
    <WarningNote
      v-if="fliesOn(options)"
      :title="t('firstSetup.failsafes.fliesOnTitle')"
      data-testid="failsafes-flies-on"
    >
      {{ t('firstSetup.failsafes.fliesOn') }}
    </WarningNote>
    <WarningNote
      v-if="noLimits"
      :title="t('firstSetup.failsafes.noLimitsTitle')"
      data-testid="failsafes-no-limits"
    >
      {{ t('firstSetup.failsafes.noLimits') }}
    </WarningNote>
    <SettingsCard
      :title="t('firstSetup.failsafes.title')"
      :description="t('firstSetup.failsafes.description')"
    >
      <ReviewAndWrite :wanted="wanted" :optional="[FAILSAFE_OPTIONS]" testid="failsafes">
        <dl class="m-0 grid grid-cols-[14rem_minmax(0,1fr)] gap-x-5 gap-y-2 text-body-sm">
          <template v-for="f in FAILSAFES" :key="f.name">
            <dt class="font-semibold">{{ t(`firstSetup.failsafes.when.${f.id}`) }}</dt>
            <dd class="m-0 text-fg-muted">
              {{ t(`firstSetup.failsafes.then.${effect(f.id)}`) }}
            </dd>
          </template>
        </dl>
      </ReviewAndWrite>
      <ul
        class="m-0 flex list-disc flex-col gap-1.5 border-t border-line pt-4 pl-5 text-body-sm text-fg-muted"
      >
        <li v-for="n in NOTES" :key="n">{{ t(`firstSetup.failsafes.note${n}`) }}</li>
      </ul>
    </SettingsCard>
  </SetupStep>
</template>
