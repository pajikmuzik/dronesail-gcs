<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, StateView, SwitchField, TextField } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import ConnectForm from '@/features/connect/ConnectForm.vue'
import GcsWarnings from '@/features/connect/GcsWarnings.vue'
import LinkCard from '@/features/connect/LinkCard.vue'
import OutputsSection from '@/features/connect/OutputsSection.vue'
import SavedLinks from '@/features/connect/SavedLinks.vue'
import TlogStatus from '@/features/connect/TlogStatus.vue'
import SettingsPageHeader from './SettingsPageHeader.vue'

/**
 * Advanced connections: several links at once (for example a radio plus an
 * IP link as backup), forwarding to other tools, saved connections and
 * telemetry recording. The dock's Connect popover covers the simple case of
 * one link to one vehicle.
 */
const { t } = useI18n()
const gcs = useGcsStore()
const settings = useSettingsStore()

const recordTlogs = computed({
  get: () => settings.settings.tlog_enabled,
  set: (value) => void settings.update({ tlog_enabled: value }),
})

/** ArduPilot checkout for "Start new" SITL; saved on submit, not per keystroke. */
const sitlDir = ref(settings.settings.sitl_ardupilot_dir ?? '')
watch(
  () => settings.settings.sitl_ardupilot_dir,
  (dir) => (sitlDir.value = dir ?? ''),
)
function saveSitlDir() {
  const dir = sitlDir.value.trim()
  void settings.update({ sitl_ardupilot_dir: dir ? dir : null })
}
const sitlBuilt = computed(() => gcs.sitl.available.map((v) => t(`connect.sitlVehicles.${v}`)).join(', '))
</script>

<template>
  <div class="flex flex-col gap-8" data-testid="connection-page">
    <SettingsPageHeader
      :title="t('settings.categories.connection.title')"
      :description="t('settings.categories.connection.description')"
    />

    <GcsWarnings />

    <!-- One column: every section has the same width, in reading order. -->
    <section class="flex flex-col gap-3">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('connectionPage.links') }}</h2>
      <p class="m-0 text-body-sm text-fg-muted">{{ t('connectionPage.linksHint') }}</p>
      <LinkCard
        v-for="link in gcs.links"
        :key="link.id"
        :link="link"
        :vehicles="gcs.vehicles"
        @disconnect="gcs.closeLink"
      />
      <StateView v-if="!gcs.links.length" compact :title="t('connect.noActiveLinks')" />
    </section>

    <section class="flex flex-col gap-3" data-testid="add-link-section">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('connectionPage.addLink') }}</h2>
      <ConnectForm :submit-label="gcs.links.length ? t('connectionPage.addLinkButton') : undefined" />
      <SavedLinks />
    </section>

    <OutputsSection />

    <section class="flex flex-col gap-3" data-testid="sitl-section">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('connectionPage.sitl') }}</h2>
      <p class="m-0 text-body-sm text-fg-muted">{{ t('connectionPage.sitlDirHint') }}</p>
      <form class="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-3" @submit.prevent="saveSitlDir">
        <TextField
          v-model="sitlDir"
          :label="t('connectionPage.sitlDir')"
          :placeholder="gcs.sitl.ardupilot_dir ?? ''"
        />
        <AppButton type="submit" class="min-w-40">{{ t('connectionPage.sitlDirSave') }}</AppButton>
      </form>
      <p v-if="gcs.sitl.ardupilot_dir" class="m-0 flex flex-col text-caption text-fg-muted" role="status">
        <span class="truncate">{{ t('connectionPage.sitlFound', { dir: gcs.sitl.ardupilot_dir }) }}</span>
        <span>{{ t('connectionPage.sitlFoundVehicles', { vehicles: sitlBuilt }) }}</span>
      </p>
      <p v-else class="m-0 text-caption text-warn" role="status">{{ t('connectionPage.sitlNotFound') }}</p>
    </section>

    <section class="flex flex-col gap-3">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('connectionPage.tlog') }}</h2>
      <SwitchField
        v-model="recordTlogs"
        :label="t('connectionPage.recordTlogs')"
        :description="t('connectionPage.recordTlogsHint')"
      />
      <TlogStatus />
    </section>
  </div>
</template>
