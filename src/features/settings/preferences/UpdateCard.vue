<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, AppDialog, ConfirmDialog, ProgressBar, SwitchField } from '@/ui'
import { fileSize } from '@/features/logs/logText'
import type { UpdateError } from '@/services/updatesApi'
import { useSettingsStore } from '@/stores/settings'
import { useUpdatesStore } from '@/stores/updates'
import SettingsCard from '../shared/SettingsCard.vue'

/**
 * Preferences › About › Updates (ADR 0035). One button leads through the
 * steps: check, download, install. Each needs a press, and none works while a
 * vehicle is armed or busy.
 */
const { t } = useI18n()
const updates = useUpdatesStore()
const settings = useSettingsStore()

onMounted(() => {
  updates.pageOpen = true
  void updates.start()
})
onBeforeUnmount(() => (updates.pageOpen = false))

const atStart = computed({
  get: () => settings.settings.update_check_at_start,
  set: (value) => void settings.update({ update_check_at_start: value }),
})

function errorText(error: UpdateError): string {
  const message = 'message' in error ? error.message : ''
  return t(`updates.error.${error.kind}`, { message })
}

const text = computed(() => {
  const s = updates.status
  switch (s.state) {
    case 'available':
      return t('updates.status.available', { version: s.version })
    case 'downloading':
      return t('updates.status.downloading', {
        version: s.version,
        done: fileSize(s.done_bytes),
        total: fileSize(s.total_bytes),
      })
    case 'ready':
    case 'installing':
    case 'installed':
      return t(`updates.status.${s.state}`, { version: s.version })
    case 'failed':
      return errorText(s.error)
    default:
      return t(`updates.status.${s.state}`)
  }
})

const confirming = ref(false)
// The question goes away when a vehicle is armed in the meantime.
watch(
  () => updates.blocker,
  (blocker) => blocker && (confirming.value = false),
)

interface Step {
  label: string
  run: () => void
  /** Not while a vehicle is armed or busy. */
  waits: boolean
  primary?: boolean
  loading?: boolean
}
const step = computed<Step>(() => {
  switch (updates.status.state) {
    case 'available':
      return updates.way === 'in_app'
        ? { label: t('updates.download'), run: updates.download, waits: true, primary: true }
        : { label: t('updates.openPage'), run: updates.openPage, waits: true, primary: true }
    case 'downloading':
      return { label: t('common.cancel'), run: updates.cancel, waits: false }
    case 'ready':
      return { label: t('updates.install'), run: () => (confirming.value = true), waits: true, primary: true }
    case 'installing':
      return { label: t('updates.install'), run: () => {}, waits: false, primary: true, loading: true }
    case 'installed':
      return { label: t('updates.restart'), run: updates.restart, waits: true, primary: true }
    default:
      return {
        label: t('updates.check'),
        run: updates.check,
        waits: false,
        loading: updates.status.state === 'checking',
      }
  }
})

/** Why the step can't be taken now, or what else there is to know about it. */
const note = computed(() => {
  if (step.value.waits && updates.blocker) return t(`updates.blocker.${updates.blocker}`)
  if (updates.status.state === 'available' && updates.way !== 'in_app') return t(`updates.way.${updates.way}`)
  return ''
})
</script>

<template>
  <SettingsCard :title="t('updates.title')" :description="t('updates.hint')">
    <!-- Room for two lines each: the button stays where it is. -->
    <div class="flex flex-col gap-2">
      <p
        class="m-0 min-h-[2lh] text-body-sm tabular-nums select-text"
        :class="{ 'text-bad': updates.status.state === 'failed' }"
        role="status"
        data-testid="update-status"
      >
        {{ text }}
      </p>
      <ProgressBar
        :percent="updates.percent"
        :label="t('updates.progress')"
        :class="{ invisible: updates.status.state !== 'downloading' }"
      />
    </div>
    <div class="flex flex-wrap gap-2">
      <AppButton
        class="min-w-52"
        :variant="step.primary ? 'primary' : 'secondary'"
        :disabled="step.waits && updates.blocker !== null"
        :loading="step.loading"
        data-testid="update-step"
        @click="step.run()"
        >{{ step.label }}</AppButton
      >
      <AppButton variant="ghost" data-testid="update-notes" @click="updates.openPage()">{{
        t('updates.notes')
      }}</AppButton>
    </div>
    <p class="m-0 min-h-[2lh] text-body-sm text-warn" data-testid="update-note">{{ note }}</p>
    <SwitchField
      v-model="atStart"
      :label="t('updates.atStart.label')"
      :description="t('updates.atStart.hint')"
    />

    <ConfirmDialog
      v-model:open="confirming"
      :title="t('updates.confirm.title')"
      :description="t('updates.confirm.description')"
      :confirm-label="t('updates.install')"
      @confirm="updates.install()"
    />
    <!-- Nothing else may be started while the app's files are replaced. -->
    <AppDialog
      :open="updates.status.state === 'installing'"
      :title="t('updates.installing.title')"
      :description="t('updates.installing.description')"
      width="sm"
      required
    />
  </SettingsCard>
</template>
