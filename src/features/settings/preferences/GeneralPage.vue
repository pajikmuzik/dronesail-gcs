<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Sun, Moon, Monitor } from '@lucide/vue'
import { AppButton, NumberField, SegmentedControl } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'
import SettingsCard from '../shared/SettingsCard.vue'

/**
 * Preferences › General. Theme and units apply at once (display only). The GCS system
 * id affects MAVLink identity, so it uses explicit Save / Revert.
 */
const { t } = useI18n()
const store = useSettingsStore()
const router = useRouter()
const ui = useUiStore()
const gcs = useGcsStore()

const themeOptions = computed(() => [
  { value: 'system' as const, label: t('preferences.theme.system'), icon: Monitor },
  { value: 'light' as const, label: t('preferences.theme.light'), icon: Sun },
  { value: 'dark' as const, label: t('preferences.theme.dark'), icon: Moon },
])
const unitOptions = computed(() => [
  { value: 'metric' as const, label: t('preferences.units.metric') },
  { value: 'imperial' as const, label: t('preferences.units.imperial') },
])

const theme = computed({
  get: () => store.settings.theme,
  set: (value) => void store.update({ theme: value }),
})
const units = computed({
  get: () => store.settings.units,
  set: (value) => void store.update({ units: value }),
})

// Draft value with Save / Revert.
const sysidDraft = ref<number | null>(store.settings.gcs_system_id)
watch(
  () => store.settings.gcs_system_id,
  (value) => (sysidDraft.value = value),
)
const sysidError = computed(() => {
  const v = sysidDraft.value
  return v === null || !Number.isInteger(v) || v < 1 || v > 255 ? t('preferences.sysid.invalid') : undefined
})
const sysidDirty = computed(() => sysidDraft.value !== store.settings.gcs_system_id)

async function saveSysid() {
  if (sysidError.value || sysidDraft.value === null) return
  await store.update({ gcs_system_id: sysidDraft.value })
}

// The guide opens over Live, where the things it describes are.
const armed = computed(() => gcs.vehicles.some((v) => v.armed))
async function openGuide() {
  await router.push({ name: 'live' })
  ui.guideOpen = true
}
</script>

<template>
  <div class="grid items-start gap-5 xl:grid-cols-2">
    <SettingsCard :title="t('preferences.appearance')">
      <div class="flex flex-col gap-1.5">
        <span class="text-label font-medium text-fg-muted">{{ t('preferences.theme.label') }}</span>
        <SegmentedControl
          v-model="theme"
          :options="themeOptions"
          :label="t('preferences.theme.label')"
          class="self-start"
        />
      </div>
      <div class="flex flex-col gap-1.5">
        <span class="text-label font-medium text-fg-muted">{{ t('preferences.units.label') }}</span>
        <SegmentedControl
          v-model="units"
          :options="unitOptions"
          :label="t('preferences.units.label')"
          class="self-start"
        />
        <p class="m-0 text-caption text-fg-muted">{{ t('preferences.units.hint') }}</p>
      </div>
    </SettingsCard>

    <SettingsCard
      :title="t('preferences.guide.title')"
      :description="t('preferences.guide.hint')"
      class="xl:order-last"
    >
      <AppButton class="self-start" :disabled="armed" data-testid="open-guide" @click="openGuide">{{
        t('preferences.guide.open')
      }}</AppButton>
      <AppButton
        class="self-start"
        :disabled="armed"
        data-testid="open-safety"
        @click="ui.safetyOpen = true"
        >{{ t('preferences.guide.safety') }}</AppButton
      >
    </SettingsCard>

    <SettingsCard :title="t('preferences.mavlink')">
      <NumberField
        v-model="sysidDraft"
        :label="t('preferences.sysid.label')"
        :min="1"
        :max="255"
        :hint="t('preferences.sysid.hint')"
        :error="sysidError"
      />
      <div class="flex items-center gap-2">
        <AppButton variant="primary" :disabled="!sysidDirty || !!sysidError" @click="saveSysid">{{
          t('common.save')
        }}</AppButton>
        <AppButton
          variant="ghost"
          :disabled="!sysidDirty"
          @click="sysidDraft = store.settings.gcs_system_id"
          >{{ t('common.revert') }}</AppButton
        >
        <span class="text-caption text-warn" :class="{ invisible: !sysidDirty }">{{
          t('common.unsaved')
        }}</span>
      </div>
    </SettingsCard>
  </div>
</template>
