<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { RefreshCw } from '@lucide/vue'
import { AppButton, StateView } from '@/ui'
import { useParamsStore } from '@/stores/params'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useParamValue } from '../shared/useParamValue'

/**
 * The type of a sensor, and the rest of its page only once there is one:
 * ArduPilot leaves a sensor's other parameters out of its list while the
 * type is "none". The list is read again by itself when that changes
 * (`params.outdated`); the button is for a read that failed.
 */
const props = defineProps<{
  /** `FLOW_TYPE`, `VISO_TYPE`, `RNGFNDn_TYPE`. */
  type: string
  /** A parameter the vehicle lists only while the sensor is on. */
  detail: string
}>()
const { t } = useI18n()
const params = useParamsStore()
const type = useParamValue(() => props.type)
const detail = useParamValue(() => props.detail)

const state = computed(() => {
  if (!type.param.value) return 'missing'
  if (type.current.value === 0) return 'off'
  if (detail.param.value) return 'on'
  return params.busy ? 'reading' : 'unread'
})
</script>

<template>
  <SettingsCard v-if="state === 'missing'" data-testid="sensor-missing">
    <StateView
      :title="t('sensors.gate.missing')"
      :description="t('sensors.gate.missingHint', { name: props.type })"
    />
  </SettingsCard>
  <template v-else>
    <SettingsCard :title="t('sensors.gate.title')" data-testid="sensor-type">
      <div class="flex flex-col">
        <ParamField :key="props.type" :name="props.type" />
      </div>
    </SettingsCard>
    <slot v-if="state === 'on'" />
    <SettingsCard v-else :data-testid="`sensor-${state}`">
      <StateView
        v-if="state === 'off'"
        :title="t('sensors.gate.off')"
        :description="t('sensors.gate.offHint')"
      />
      <StateView v-else-if="state === 'reading'" :title="t('fc.state.reading')" />
      <StateView v-else :title="t('sensors.gate.unread')" :description="t('sensors.gate.unreadHint')">
        <AppButton data-testid="sensor-read" @click="params.download()">
          <template #icon><RefreshCw class="size-4" aria-hidden="true" /></template>
          {{ t('sensors.gate.read') }}
        </AppButton>
      </StateView>
    </SettingsCard>
  </template>
</template>
