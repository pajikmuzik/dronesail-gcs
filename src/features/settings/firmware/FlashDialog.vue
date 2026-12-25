<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Save } from '@lucide/vue'
import { AppButton, AppDialog, HoldButton } from '@/ui'
import { useFirmwareStore } from '@/stores/firmware'
import { useParamsStore } from '@/stores/params'
import { useGcsStore } from '@/stores/gcs'
import WarningNote from '../shared/WarningNote.vue'
import { firmwareOf, losesParameters } from './firmwareView'

/**
 * The two steps before a flash (ADR 0017): what happens to which board, then
 * a tick and a hold. It closes as soon as the board, the file or the vehicle
 * is no longer the one it asks about.
 */
const HOLD_MS = 3000

const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()
const firmware = useFirmwareStore()
const params = useParamsStore()
const gcs = useGcsStore()

const step = ref<'what' | 'confirm'>('what')
const ticked = ref(false)
watch([open, step], () => (ticked.value = false))
watch(open, () => (step.value = 'what'))
watch(
  () => firmware.confirmKey,
  () => (open.value = false),
)

const file = computed(() => firmware.file)
const release = computed(() => file.value?.release ?? null)
const from = computed(() => (firmware.target ? firmwareOf(firmware.target) : null))
const to = computed(() => release.value?.vehicle ?? null)

const oldText = computed(() => {
  const v = firmware.target
  if (!v) return t('firmware.dialog.unknown')
  return `${from.value ? t(`firmware.vehicle.${from.value}`) : t(`vehicle.class.${v.class}`)} ${v.firmware_version ?? '—'}`
})
const newText = computed(() => {
  const r = release.value
  if (!r) return t('firmware.dialog.ownFile', { file: file.value?.file_name ?? '—' })
  return `${t(`firmware.vehicle.${r.vehicle}`)} ${t(`firmware.channel.${r.channel}`, { version: r.version })}`
})
const facts = computed(() => [
  { key: 'forBoard', value: firmware.fileFor },
  { key: 'port', value: firmware.port ?? t('firmware.dialog.waitPort') },
  { key: 'now', value: oldText.value },
  { key: 'new', value: newText.value },
])

/** `unknown`: the old or the new type is not known, so the pilot has to. */
const typeChange = computed<'none' | 'loses' | 'unknown'>(() => {
  if (!from.value || !to.value) return 'unknown'
  return losesParameters(from.value, to.value) ? 'loses' : 'none'
})

/** Parameters are kept only for the vehicle shown in the app. */
const canBackUp = computed(
  () => firmware.target !== null && firmware.target.system_id === gcs.activeVehicle?.system_id,
)

function confirm() {
  if (!ticked.value) return
  open.value = false
  void firmware.flash(false)
}
</script>

<template>
  <AppDialog
    v-model:open="open"
    :title="step === 'what' ? t('firmware.dialog.title') : t('firmware.dialog.titleConfirm')"
    :description="
      step === 'what'
        ? t('firmware.dialog.risk')
        : t('firmware.dialog.confirmText', { firmware: newText, board: firmware.fileFor })
    "
  >
    <div v-if="step === 'what'" class="flex flex-col gap-4" data-testid="flash-step-what">
      <dl class="m-0 grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-2 text-body-sm">
        <template v-for="fact in facts" :key="fact.key">
          <dt class="text-fg-muted">{{ t(`firmware.dialog.${fact.key}`) }}</dt>
          <dd class="m-0 font-medium [overflow-wrap:anywhere]" :data-testid="`flash-${fact.key}`">
            {{ fact.value }}
          </dd>
        </template>
      </dl>
      <WarningNote
        v-if="typeChange === 'loses' && from && to"
        :title="t('firmware.dialog.typeChange')"
        data-testid="flash-type-change"
      >
        {{
          t('firmware.dialog.typeChangeText', {
            from: t(`firmware.vehicle.${from}`),
            to: t(`firmware.vehicle.${to}`),
          })
        }}
      </WarningNote>
      <WarningNote
        v-if="release?.channel === 'beta' || release?.channel === 'dev'"
        :title="t('firmware.dialog.beta')"
      >
        {{ t('firmware.dialog.betaText') }}
      </WarningNote>
      <WarningNote v-if="release?.channel === 'older_stable'" :title="t('firmware.dialog.older')">
        {{ t('firmware.dialog.olderText') }}
      </WarningNote>
      <p v-if="typeChange === 'unknown'" class="m-0 text-body-sm text-fg-muted">
        {{ t('firmware.dialog.typeUnknown') }}
      </p>
      <div
        v-if="canBackUp"
        class="flex items-center justify-between gap-4 rounded-md bg-surface-2 px-4 py-3"
        data-testid="flash-backup"
      >
        <div class="flex min-w-0 flex-col gap-0.5 text-body-sm">
          <span class="font-medium">{{ t('firmware.dialog.backup') }}</span>
          <span class="text-fg-muted">{{
            params.current ? t('firmware.dialog.backupText') : t('firmware.dialog.backupReading')
          }}</span>
        </div>
        <AppButton v-if="params.current" class="shrink-0" @click="params.exportFile()">
          <template #icon><Save class="size-4" aria-hidden="true" /></template>
          {{ t('firmware.dialog.backupSave') }}
        </AppButton>
        <AppButton v-else class="shrink-0" :loading="params.busy" @click="params.download()">
          {{ t('firmware.dialog.backupRead') }}
        </AppButton>
      </div>
    </div>
    <label
      v-else
      class="flex min-h-hit cursor-pointer items-center gap-3 rounded-md bg-surface-2 px-4 py-3 text-body-sm"
      data-testid="flash-step-confirm"
    >
      <input
        v-model="ticked"
        type="checkbox"
        class="size-5 shrink-0 accent-[var(--accent)]"
        data-testid="flash-tick"
      />
      {{ t('firmware.dialog.tick') }}
    </label>
    <template #footer>
      <template v-if="step === 'what'">
        <AppButton variant="ghost" @click="open = false">{{ t('common.cancel') }}</AppButton>
        <AppButton variant="primary" data-testid="flash-next" @click="step = 'confirm'">
          {{ t('firmware.dialog.next') }}
        </AppButton>
      </template>
      <template v-else>
        <AppButton variant="ghost" @click="step = 'what'">{{ t('firmware.dialog.back') }}</AppButton>
        <HoldButton
          class="min-w-40"
          :label="t('firmware.dialog.hold')"
          :hold-ms="HOLD_MS"
          :disabled="!ticked"
          data-testid="flash-hold"
          @confirm="confirm"
        />
      </template>
    </template>
  </AppDialog>
</template>
