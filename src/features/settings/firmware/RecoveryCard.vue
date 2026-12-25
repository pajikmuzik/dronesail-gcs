<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { FirmwareRelease } from '@/services/firmwareApi'
import SettingsCard from '../shared/SettingsCard.vue'

/** What to do after a failed flash, up to DFU, which the app only explains. */
const props = defineProps<{ release: FirmwareRelease | null }>()
const { t } = useI18n()

const STEPS = ['again', 'cable', 'previous', 'dfu'] as const
const SERVER = 'https://firmware.ardupilot.org/'
const GUIDE = 'https://ardupilot.org/copter/docs/common-loading-firmware-onto-chibios-only-boards.html'
/** The folder that holds the `_with_bl.hex` file next to the release. */
const folder = computed(() =>
  props.release ? SERVER + props.release.path.slice(0, props.release.path.lastIndexOf('/') + 1) : null,
)
</script>

<template>
  <SettingsCard :title="t('firmware.recovery.title')" :description="t('firmware.recovery.description')">
    <ol class="m-0 flex list-decimal flex-col gap-3 pl-5 text-body-sm marker:text-fg-muted">
      <li v-for="step in STEPS" :key="step" class="pl-1">
        <span class="font-medium">{{ t(`firmware.recovery.${step}`) }}</span>
        <p class="m-0 text-fg-muted">{{ t(`firmware.recovery.${step}Text`) }}</p>
        <dl v-if="step === 'dfu'" class="m-0 mt-2 flex flex-col gap-1 text-caption">
          <div v-if="folder" class="flex flex-wrap gap-x-2">
            <dt class="text-fg-muted">{{ t('firmware.recovery.dfuFile') }}</dt>
            <dd class="m-0 font-mono select-text [overflow-wrap:anywhere]">{{ folder }}</dd>
          </div>
          <div class="flex flex-wrap gap-x-2">
            <dt class="text-fg-muted">{{ t('firmware.recovery.dfuGuide') }}</dt>
            <dd class="m-0 font-mono select-text [overflow-wrap:anywhere]">{{ GUIDE }}</dd>
          </div>
        </dl>
      </li>
    </ol>
  </SettingsCard>
</template>
