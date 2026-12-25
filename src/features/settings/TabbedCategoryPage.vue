<script setup lang="ts">
import { computed, provide, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { Construction } from '@lucide/vue'
import { StateView } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import type { SettingsCategory, SettingsTab } from './categories'
import { SETTINGS_IN_TAB } from './settingsContext'
import LinkLostNotice from './shared/LinkLostNotice.vue'
import RebootBanner from './shared/RebootBanner.vue'
import SettingsCard from './shared/SettingsCard.vue'
import ArmingChecksCard from './setup/ArmingChecksCard.vue'
import PrearmPage from './setup/PrearmPage.vue'
import SensorsPage from './setup/SensorsPage.vue'
import CompassPage from './sensors/CompassPage.vue'
import GpsPage from './sensors/GpsPage.vue'
import HwIdPage from './sensors/HwIdPage.vue'
import ImuPage from './sensors/ImuPage.vue'
import OpticalFlowPage from './sensors/OpticalFlowPage.vue'
import RangefinderPage from './sensors/RangefinderPage.vue'
import VisionPage from './sensors/VisionPage.vue'
import EkfPage from './fc/EkfPage.vue'
import FrameTypePage from './fc/FrameTypePage.vue'
import MotorsPage from './fc/MotorsPage.vue'
import OsdPage from './fc/OsdPage.vue'
import OtherPage from './fc/OtherPage.vue'
import PidTuningPage from './fc/PidTuningPage.vue'
import PortsPage from './fc/PortsPage.vue'
import RcInputPage from './fc/RcInputPage.vue'
import OverviewPage from './first-setup/OverviewPage.vue'
import FirstFrame from './first-setup/FrameStep.vue'
import FirstAccel from './first-setup/AccelStep.vue'
import FirstReceiver from './first-setup/ReceiverStep.vue'
import FirstModes from './first-setup/ModesStep.vue'
import FirstMotors from './first-setup/MotorsStep.vue'
import FirstBattery from './first-setup/BatteryStep.vue'
import FirstFailsafes from './first-setup/FailsafesStep.vue'
import FirstCompass from './first-setup/CompassStep.vue'
import FirstReady from './first-setup/ReadyStep.vue'
import FirstQuickTune from './first-setup/QuickTuneStep.vue'
import FilesPage from './files/FilesPage.vue'
import SavedLogsPage from './logs/SavedLogsPage.vue'
import VehicleLogsPage from './logs/VehicleLogsPage.vue'
import AboutPage from './preferences/AboutPage.vue'
import GeneralPage from './preferences/GeneralPage.vue'
import MapPage from './preferences/MapPage.vue'
import InspectorPage from './tools/InspectorPage.vue'

/**
 * One sub-page of a category that has them (ADR 0008); the sidebar picks it. Title and the reboot notice share one row, the explanation sits below,
 * then the content. Sub-pages not built yet say which milestone fills them.
 */
const props = defineProps<{ category: SettingsCategory; tab: SettingsTab }>()
const { t } = useI18n()

provide(SETTINGS_IN_TAB, true)

/** Categories whose pages show live values and settings read from the vehicle. */
const LIVE_CATEGORIES: readonly string[] = ['first-setup', 'flight-controller', 'sensors']
const gcs = useGcsStore()
const linkLost = computed(
  () => LIVE_CATEGORIES.includes(props.category.id) && (gcs.activeVehicle?.stale ?? false),
)

/**
 * Sub-pages built so far, by `category/tab`. The M4.3 pages are shown here
 * until their rebuilt versions replace them (M4.R1 Health, M4.R3 RC Input).
 */
const TAB_PAGES: Record<string, readonly Component[]> = {
  'first-setup/overview': [OverviewPage],
  'first-setup/frame': [FirstFrame],
  'first-setup/accel': [FirstAccel],
  'first-setup/receiver': [FirstReceiver],
  'first-setup/modes': [FirstModes],
  'first-setup/motors': [FirstMotors],
  'first-setup/battery': [FirstBattery],
  'first-setup/failsafes': [FirstFailsafes],
  'first-setup/compass': [FirstCompass],
  'first-setup/ready': [FirstReady],
  'first-setup/quicktune': [FirstQuickTune],
  'sensors/health': [PrearmPage, ArmingChecksCard, SensorsPage],
  'sensors/imu': [ImuPage],
  'sensors/compass': [CompassPage],
  'sensors/gps': [GpsPage],
  'sensors/vision': [VisionPage],
  'sensors/optical-flow': [OpticalFlowPage],
  'sensors/rangefinder': [RangefinderPage],
  'sensors/hw-id': [HwIdPage],
  'flight-controller/frame': [FrameTypePage],
  'flight-controller/motors': [MotorsPage],
  'flight-controller/rc-input': [RcInputPage],
  'flight-controller/ports': [PortsPage],
  'flight-controller/pid-tuning': [PidTuningPage],
  'flight-controller/ekf': [EkfPage],
  'flight-controller/osd': [OsdPage],
  'flight-controller/other': [OtherPage],
  'logs/vehicle': [VehicleLogsPage],
  'logs/saved': [SavedLogsPage],
  'tools/mavlink-inspector': [InspectorPage],
  'tools/files': [FilesPage],
  'preferences/general': [GeneralPage],
  'preferences/map': [MapPage],
  'preferences/about': [AboutPage],
}

const pages = computed(() => TAB_PAGES[`${props.category.id}/${props.tab.id}`] ?? [])
</script>

<template>
  <div class="flex flex-col gap-6" :data-testid="`settings-${category.id}`">
    <header class="flex flex-col gap-1 border-b border-line pb-5">
      <!-- One touch target tall; the reboot notice fits in it, so nothing below moves. -->
      <div class="flex h-hit items-center justify-between gap-6">
        <h1 class="m-0 shrink-0 text-title font-semibold tracking-tight">{{ t(`${tab.key}.title`) }}</h1>
        <!-- One notice at a time: without a link the vehicle can't be rebooted anyway. -->
        <div class="flex max-w-[60%] min-w-0 justify-end">
          <LinkLostNotice :lost="linkLost" />
          <RebootBanner v-show="!linkLost" />
        </div>
      </div>
      <p class="m-0 text-body text-fg-muted">{{ t(`${tab.key}.description`) }}</p>
    </header>
    <div v-if="pages.length > 0" class="flex flex-col gap-5">
      <component :is="page" v-for="(page, index) in pages" :key="index" />
    </div>
    <SettingsCard v-else data-testid="settings-tab-placeholder">
      <StateView
        :title="t('settings.placeholderTitle')"
        :description="t('settings.placeholderDescription', { milestone: tab.milestone })"
      >
        <template #icon><Construction class="size-6 text-fg-subtle" aria-hidden="true" /></template>
      </StateView>
    </SettingsCard>
  </div>
</template>
