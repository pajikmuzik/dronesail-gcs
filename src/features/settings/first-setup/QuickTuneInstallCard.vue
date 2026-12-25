<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Circle, CircleCheck, CircleHelp, Download, LoaderCircle, TriangleAlert } from '@lucide/vue'
import { useRouter } from 'vue-router'
import { AppButton, ConfirmDialog } from '@/ui'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { STAGES, useQuickTuneStore, type Stage, type Start } from '@/stores/quicktune'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'

/**
 * Downloads ArduPilot's QuickTune script and sets it up on the drone
 * (ADR 0029). Says first what it will do and where the script comes from.
 */
const { t } = useI18n()
const store = useQuickTuneStore()
const { vehicle, params, param } = useSetupVehicle()
const dialog = useVehicleDialog()
const router = useRouter()

const script = computed(() => (store.offer?.kind === 'script' ? store.offer.script : null))
/** Why there is no script for this firmware. */
const none = computed(() => (store.offer && store.offer.kind !== 'script' ? store.offer.kind : null))
const installed = computed(() => (param('QUIK_ENABLE') ?? 0) >= 1)
const scriptThere = computed(() => param('QUIK_ENABLE') !== null)
const job = computed(() => store.job)

type Mark = 'done' | 'running' | 'asks' | 'failed' | 'waiting'
const ICONS = {
  done: CircleCheck,
  running: LoaderCircle,
  asks: CircleHelp,
  failed: TriangleAlert,
  waiting: Circle,
}
const COLOURS = {
  done: 'text-ok',
  running: 'animate-spin text-accent',
  asks: 'text-warn',
  failed: 'text-bad',
  waiting: 'text-fg-subtle',
}
function mark(stage: Stage): Mark {
  if (job.value) {
    const at = STAGES.indexOf(job.value.stage)
    const own = STAGES.indexOf(stage)
    if (own !== at) return own < at ? 'done' : 'waiting'
    if (job.value.running) return 'running'
    return job.value.failure === null ? 'asks' : 'failed'
  }
  const done = {
    scripting: (param('SCR_ENABLE') ?? 0) > 0,
    store: scriptThere.value,
    restart: scriptThere.value,
    enable: installed.value,
  }
  return done[stage] ? 'done' : 'waiting'
}

const blocked = computed(() => {
  const v = vehicle.value
  if (!v || v.stale) return 'offline'
  if (v.armed) return 'armed'
  return params.busy || params.writing !== null || params.writeLock ? 'busy' : null
})
const canStart = computed(() => script.value !== null && blocked.value === null && !store.running)
const status = computed(() => {
  if (job.value?.running) return t('quicktune.running')
  if (job.value?.failure) return job.value.failure
  if (job.value?.asks) return t('quicktune.asks')
  return blocked.value ? t(`firstSetup.review.${blocked.value}`) : installed.value ? t('quicktune.on') : ''
})
/** The pilot's answer about the script on the card, until the dialog is confirmed. */
const answer = ref<'replace' | 'keep' | null>(null)
const options = computed<Start>(() => {
  if (answer.value) return { existing: answer.value }
  return installed.value && !job.value ? { again: true } : {}
})
function ask(existing: 'replace' | 'keep' | null) {
  answer.value = existing
  dialog.value = true
}
/** What the dialog says: only the parts that are still missing, and always a restart. */
const jobText = computed(() => {
  if (scriptThere.value && !installed.value && !job.value) return 'enable'
  const what = answer.value === 'keep' || job.value?.stored ? 'startOnly' : 'store'
  return store.reboots(options.value) ? `${what}Reboot` : what
})
const label = computed(() => {
  if (job.value) return t('quicktune.goOn')
  if (installed.value) return t('quicktune.again')
  return t(scriptThere.value ? 'quicktune.enable' : 'quicktune.start')
})
</script>

<template>
  <SettingsCard
    :title="t('quicktune.install.title')"
    :description="t('quicktune.install.description')"
    data-testid="quicktune-install"
  >
    <WarningNote v-if="none" :title="t('quicktune.noScriptTitle')" data-testid="quicktune-none">
      {{ t(`quicktune.none.${none}`) }}
    </WarningNote>
    <WarningNote v-else-if="script?.for_development" :title="t('quicktune.developmentTitle')">
      {{ t('quicktune.development', { release: script.release }) }}
    </WarningNote>
    <WarningNote
      v-else-if="script && !script.known"
      :title="t('quicktune.untestedTitle')"
      data-testid="quicktune-untested"
    >
      {{ t('quicktune.untested', { release: script.release }) }}
    </WarningNote>

    <ol class="m-0 flex list-none flex-col p-0">
      <li
        v-for="stage in STAGES"
        :key="stage"
        class="flex min-h-11 items-center gap-3 border-b border-line py-2 text-body-sm last:border-0"
        :data-testid="`quicktune-stage-${stage}`"
        :data-state="mark(stage)"
      >
        <component
          :is="ICONS[mark(stage)]"
          class="size-5 shrink-0"
          :class="COLOURS[mark(stage)]"
          aria-hidden="true"
        />
        <span class="min-w-0 flex-1">{{ t(`quicktune.stage.${stage}`) }}</span>
        <span class="text-fg-muted">{{ t(`quicktune.mark.${mark(stage)}`) }}</span>
      </li>
    </ol>

    <dl v-if="script" class="m-0 grid grid-cols-[7rem_minmax(0,1fr)] gap-x-4 gap-y-1 text-body-sm">
      <dt class="text-fg-muted">{{ t('quicktune.release') }}</dt>
      <dd class="m-0">{{ script.release }}</dd>
      <dt class="text-fg-muted">{{ t('quicktune.source') }}</dt>
      <dd class="m-0 break-all select-text" data-testid="quicktune-url">{{ script.url }}</dd>
    </dl>

    <div class="flex min-h-hit items-center justify-end gap-3">
      <p
        class="m-0 mr-auto text-body-sm"
        :class="job?.failure ? 'font-medium text-bad' : 'text-fg-muted'"
        :role="job?.failure ? 'alert' : 'status'"
        data-testid="quicktune-status"
      >
        {{ status }}
      </p>
      <template v-if="job?.asks">
        <AppButton :disabled="!canStart" data-testid="quicktune-keep" @click="ask('keep')">
          {{ t('quicktune.keep') }}
        </AppButton>
        <AppButton
          variant="primary"
          :disabled="!canStart"
          data-testid="quicktune-replace"
          @click="ask('replace')"
        >
          {{ t('quicktune.replace') }}
        </AppButton>
      </template>
      <AppButton
        v-else
        :variant="installed && !job ? 'secondary' : 'primary'"
        class="shrink-0"
        :disabled="!canStart"
        :loading="job?.running ?? false"
        data-testid="quicktune-start"
        @click="ask(null)"
      >
        <template #icon><Download class="size-4" aria-hidden="true" /></template>
        {{ label }}
      </AppButton>
    </div>
    <div class="flex min-h-hit items-center justify-between gap-3 border-t border-line pt-3">
      <p class="m-0 text-body-sm text-fg-muted">{{ t('quicktune.offline') }}</p>
      <AppButton
        class="shrink-0"
        data-testid="quicktune-files"
        @click="router.push({ name: 'settings', params: { category: 'tools', tab: 'files' } })"
      >
        {{ t('quicktune.files') }}
      </AppButton>
    </div>

    <ConfirmDialog
      v-model:open="dialog"
      :title="t('quicktune.dialog.title')"
      :description="t(`quicktune.dialog.${jobText}`)"
      :confirm-label="answer ? t(`quicktune.${answer}`) : label"
      @confirm="store.start(options)"
    >
      <p v-if="script && jobText.startsWith('store')" class="m-0 text-body-sm break-all text-fg-muted">
        {{ script.url }}
      </p>
    </ConfirmDialog>
  </SettingsCard>
</template>
