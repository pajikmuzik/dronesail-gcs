<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl } from '@/ui'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { useParamValue } from '../shared/useParamValue'

/**
 * Flight Controller › EKF (advanced): which filter runs (`AHRS_EKF_TYPE`),
 * EKF3's IMUs and options, and its three source sets
 * (`EK3_SRCn_POSXY/VELXY/POSZ/VELZ/YAW`). Set 1 is used from boot; sets 2
 * and 3 are selected in flight by an RC switch (`RCx_OPTION` 90) or
 * `MAV_CMD_SET_EKF_SOURCE_SET`. EKF2 is shown only while it is selected.
 */
const { t } = useI18n()

/** `AHRS_EKF_TYPE` value for EKF2 (4.7.1 metadata: 2 = Enable EKF2). */
const EKF2 = 2
const ekfType = useParamValue('AHRS_EKF_TYPE')
const showEkf2 = computed(() => ekfType.shown.value === EKF2)

const SETS = ['1', '2', '3'] as const
const set = ref<(typeof SETS)[number]>('1')
const setOptions = computed(() => SETS.map((s) => ({ value: s, label: t('fc.ekf.set', { n: s }) })))
const SOURCES = ['POSXY', 'VELXY', 'POSZ', 'VELZ', 'YAW'] as const
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="ekf-page">
      <WarningNote :title="t('fc.ekf.warnTitle')">{{ t('fc.ekf.warn') }}</WarningNote>

      <SettingsCard :title="t('fc.ekf.filter')" :description="t('fc.ekf.filterHint')">
        <div class="flex flex-col">
          <ParamField name="AHRS_EKF_TYPE" />
          <ParamField name="EK3_ENABLE" />
          <ParamField name="EK3_IMU_MASK" />
          <ParamField name="EK3_SRC_OPTIONS" />
        </div>
      </SettingsCard>

      <SettingsCard
        :title="t('fc.ekf.sources')"
        :description="t('fc.ekf.sourcesHint')"
        data-testid="ekf-sources"
      >
        <template #actions>
          <SegmentedControl v-model="set" :options="setOptions" :label="t('fc.ekf.pickSet')" />
        </template>
        <div class="flex flex-col">
          <ParamField v-for="s in SOURCES" :key="`${set}-${s}`" :name="`EK3_SRC${set}_${s}`" />
        </div>
      </SettingsCard>

      <SettingsCard
        v-if="showEkf2"
        :title="t('fc.ekf.ekf2')"
        :description="t('fc.ekf.ekf2Hint')"
        data-testid="ekf2"
      >
        <div class="flex flex-col">
          <ParamField name="EK2_ENABLE" />
          <ParamField name="EK2_IMU_MASK" />
          <ParamField name="EK2_GPS_TYPE" />
          <ParamField name="EK2_ALT_SOURCE" />
        </div>
      </SettingsCard>
    </div>
  </ParamsReady>
</template>
