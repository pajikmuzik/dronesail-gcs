<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { usePageStreams } from '../shared/usePageStreams'
import MotorTestCard from './MotorTestCard.vue'
import OutputsCard from './OutputsCard.vue'

/**
 * Flight Controller › Motors: the motor test, then the live servo outputs
 * with the picked output's settings and the ESC settings beside them. Every value
 * is written through `ParamField`; the ESC protocol is only changed by the
 * pilot (a hint, never an automatic change).
 */
const { t } = useI18n()
usePageStreams('outputs')

const output = ref(1)
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="motors-page">
      <MotorTestCard />
      <!-- Both columns end on one line: the output rows take up the slack. -->
      <div class="grid gap-5 xl:grid-cols-[minmax(0,1fr)_28.5rem] 2xl:grid-cols-[minmax(0,1fr)_36rem]">
        <OutputsCard v-model:selected="output" />
        <div class="flex flex-col gap-5">
          <SettingsCard :title="t('fc.motors.outputs.output', { n: output })" data-testid="output-settings">
            <div class="flex flex-col">
              <ParamField
                v-for="suffix in ['FUNCTION', 'MIN', 'TRIM', 'MAX', 'REVERSED']"
                :key="`${output}-${suffix}`"
                :name="`SERVO${output}_${suffix}`"
              />
            </div>
          </SettingsCard>
          <SettingsCard
            class="flex-1"
            :title="t('fc.motors.esc.title')"
            :description="t('fc.motors.esc.description')"
            data-testid="esc"
          >
            <div class="flex flex-col">
              <ParamField name="MOT_PWM_TYPE" :hint="t('fc.motors.esc.typeHint')" />
              <ParamField name="MOT_PWM_MIN" />
              <ParamField name="MOT_PWM_MAX" />
              <ParamField name="MOT_SPIN_ARM" />
              <ParamField name="MOT_SPIN_MIN" />
            </div>
          </SettingsCard>
        </div>
      </div>
    </div>
  </ParamsReady>
</template>
