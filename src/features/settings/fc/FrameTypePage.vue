<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useParamValue } from '../shared/useParamValue'
import FrameChoices from './FrameChoices.vue'
import { FrameClass, USES_FRAME_TYPE } from './frameGeometry'

/**
 * Flight Controller › Frame Type: `FRAME_CLASS` and `FRAME_TYPE` as picture
 * cards (only the options in the vehicle's metadata). A card only makes a
 * draft; the parameter row under the cards writes it, with Write (Hold when
 * armed), so a frame change is always a second, deliberate step. Both take
 * effect after a reboot (the page's reboot notice offers it).
 */
const { t } = useI18n()
const frameClass = useParamValue('FRAME_CLASS')
const frameType = useParamValue('FRAME_TYPE')

/** "Undefined" is only listed while the vehicle is set to it. */
const classOptions = computed(() =>
  frameClass.options.value.filter((o) => o.value !== FrameClass.Undefined || frameClass.current.value === 0),
)
const usesType = computed(
  () => frameClass.shown.value !== null && USES_FRAME_TYPE.has(frameClass.shown.value),
)
const shownClassLabel = computed(
  () => frameClass.options.value.find((o) => o.value === frameClass.shown.value)?.label ?? '—',
)

const classPicture = (value: number) => ({
  frameClass: value,
  frameType: USES_FRAME_TYPE.has(value) ? frameType.shown.value : null,
})
const typePicture = (value: number) => ({ frameClass: frameClass.shown.value ?? 0, frameType: value })
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="frame-page">
      <SettingsCard :title="t('fc.frame.class')" :description="t('fc.frame.classHint')">
        <FrameChoices
          v-if="classOptions.length > 0"
          group="class"
          :label="t('fc.frame.class')"
          :options="classOptions"
          :current="frameClass.current.value"
          :shown="frameClass.shown.value"
          :picture="classPicture"
          @pick="frameClass.pick"
        />
        <ParamField name="FRAME_CLASS" />
      </SettingsCard>

      <SettingsCard :title="t('fc.frame.type')" :description="t('fc.frame.typeHint')">
        <template v-if="usesType">
          <FrameChoices
            v-if="frameType.options.value.length > 0"
            group="type"
            :label="t('fc.frame.type')"
            :options="frameType.options.value"
            :current="frameType.current.value"
            :shown="frameType.shown.value"
            :picture="typePicture"
            @pick="frameType.pick"
          />
          <ParamField name="FRAME_TYPE" />
        </template>
        <p v-else class="m-0 text-body-sm text-fg-muted" data-testid="frame-no-type">
          {{ t('fc.frame.noType', { frame: shownClassLabel }) }}
        </p>
      </SettingsCard>
    </div>
  </ParamsReady>
</template>
