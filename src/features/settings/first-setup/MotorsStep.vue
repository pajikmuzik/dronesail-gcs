<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { FrameClass } from '../fc/frameGeometry'
import MotorTestCard from '../fc/MotorTestCard.vue'
import { motorLayout } from '../fc/motorLayout'
import OutputsCard from '../fc/OutputsCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { usePageStreams } from '../shared/usePageStreams'
import EscCard from './EscCard.vue'
import SetupStep from './SetupStep.vue'
import { EstopOptions, switchChannels } from './switches'

/** Step 5: ESCs, then the outputs and the motor test with guided mapping. */
const { t } = useI18n()
usePageStreams('outputs')
const { param } = useSetupVehicle()

const output = ref(1)
const noStop = computed(() => switchChannels(param, EstopOptions).length === 0)
/** Frames without guided mapping: what to do by hand. */
const byHand = computed(() => {
  const cls = param('FRAME_CLASS')
  if (cls === FrameClass.Tri) return 'tri'
  const layout = motorLayout(cls, param('FRAME_TYPE'))
  if (!layout) return 'noTable'
  return layout.some((m) => m.pair !== null) ? 'coaxial' : null
})
</script>

<template>
  <SetupStep step="motors">
    <EscCard />
    <WarningNote v-if="noStop" :title="t('firstSetup.motors.noStopTitle')" data-testid="motors-no-stop">
      {{ t('firstSetup.motors.noStop') }}
    </WarningNote>
    <SettingsCard
      v-if="byHand"
      :title="t('firstSetup.motors.byHandTitle')"
      :description="t(`firstSetup.motors.${byHand}`)"
      data-testid="motors-by-hand"
    >
      <ParamField v-if="byHand === 'tri'" name="MOT_YAW_SV_ANGLE" />
    </SettingsCard>
    <MotorTestCard />
    <div class="grid gap-5 xl:grid-cols-[minmax(0,1fr)_28.5rem]">
      <OutputsCard v-model:selected="output" />
      <SettingsCard :title="t('fc.motors.outputs.output', { n: output })">
        <div class="flex flex-col">
          <ParamField
            v-for="suffix in ['FUNCTION', 'MIN', 'TRIM', 'MAX', 'REVERSED']"
            :key="`${output}-${suffix}`"
            :name="`SERVO${output}_${suffix}`"
          />
        </div>
      </SettingsCard>
    </div>
  </SetupStep>
</template>
