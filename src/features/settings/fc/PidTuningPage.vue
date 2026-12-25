<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { StateView, SwitchField } from '@/ui'
import { useParamsStore } from '@/stores/params'
import ParamField, { type ParamTwin } from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { resolveParam } from '../shared/paramAliases'
import InitialTuneCard from './InitialTuneCard.vue'
import { rollPitchDifferences, rollPitchTwin, twinAxis } from './rollPitchLock'
import { LOCKED_ROLL_NAMES, TUNING_CARDS } from './tuningCards'

/**
 * Flight Controller › PID Tuning (ADR 0013): starting values for an untuned
 * multicopter, then the controllers' own settings. Fields write as everywhere
 * else (ADR 0007); with Lock Roll/Pitch one edit writes both axes.
 */
const { t } = useI18n()
const params = useParamsStore()

const list = computed(() => params.current?.params ?? [])
const has = (name: string) => list.value.some((p) => p.name === name)
/** A helicopter has the rate gains but no thrust curve, so no starting values. */
const isCopter = computed(() => has('ATC_RAT_RLL_P'))
const isMulticopter = computed(() => has('MOT_THST_EXPO'))

const advanced = ref(false)
const lock = ref(false)
const lockedNames = computed(() => LOCKED_ROLL_NAMES.map((name) => resolveParam(name, has) ?? name))
const differences = computed(() => rollPitchDifferences(list.value, lockedNames.value))
// On from the start only when it changes nothing: a deliberate difference is never evened out unasked.
watch(
  () => params.current?.system_id,
  (id) => {
    if (id !== undefined) lock.value = differences.value.length === 0
  },
  { immediate: true },
)
function twin(name: string): ParamTwin | null {
  const other = lock.value ? rollPitchTwin(name) : null
  if (!other) return null
  return {
    name: other,
    label: t(twinAxis(name) === 'roll' ? 'fc.tune.lock.alsoRoll' : 'fc.tune.lock.alsoPitch'),
  }
}

const cards = computed(() =>
  TUNING_CARDS.map((card) => ({
    ...card,
    names: [...card.basic, ...(advanced.value ? card.advanced : [])],
  })),
)
</script>

<template>
  <ParamsReady>
    <SettingsCard v-if="!isCopter" data-testid="tuning-none">
      <StateView :title="t('fc.tune.noTuning')" :description="t('fc.tune.noTuningHint')" />
    </SettingsCard>
    <div v-else class="flex flex-col gap-5" data-testid="pid-tuning-page">
      <InitialTuneCard v-if="isMulticopter" />

      <SettingsCard
        :title="t('fc.tune.extended')"
        :description="t('fc.tune.extendedHint')"
        data-testid="tuning-options"
      >
        <div class="grid gap-x-10 gap-y-2 lg:grid-cols-2">
          <SwitchField
            v-model="lock"
            :label="t('fc.tune.lock.label')"
            :description="t('fc.tune.lock.hint')"
          />
          <SwitchField
            v-model="advanced"
            :label="t('fc.tune.advanced')"
            :description="t('fc.tune.advancedHint')"
          />
        </div>
        <p
          v-if="lock && differences.length > 0"
          class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm font-medium text-warn"
          role="status"
          data-testid="tuning-differ"
        >
          {{ t('fc.tune.lock.differ', { list: differences.join(', ') }) }}
        </p>
      </SettingsCard>

      <div class="grid items-start gap-5 2xl:grid-cols-2">
        <SettingsCard
          v-for="card in cards"
          :key="card.id"
          :title="t(`fc.tune.card.${card.id}`)"
          :description="card.hint ? t(`fc.tune.card.${card.id}Hint`) : undefined"
          :data-testid="`tuning-${card.id}`"
        >
          <div class="flex flex-col">
            <ParamField v-for="name in card.names" :key="name" :name="name" :twin="twin" />
          </div>
        </SettingsCard>
      </div>
    </div>
  </ParamsReady>
</template>
