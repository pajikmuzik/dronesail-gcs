<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleCheck, Download, FolderOpen, RefreshCw } from '@lucide/vue'
import { AppButton, ConfirmDialog, SegmentedControl, SelectField, StateView } from '@/ui'
import type { FirmwareVehicle } from '@/services/firmwareApi'
import type { SerialPortInfo } from '@/services/gcsApi'
import { useFirmwareStore, type FirmwareSource } from '@/stores/firmware'
import { useGcsStore } from '@/stores/gcs'
import { dateTime, fileSize } from '@/features/logs/logText'
import SettingsPageHeader from '../SettingsPageHeader.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import BoardTypePicker from './BoardTypePicker.vue'
import FlashDialog from './FlashDialog.vue'
import FlashProgress from './FlashProgress.vue'
import RecoveryCard from './RecoveryCard.vue'
import { vehiclesOnPort } from './firmwareView'

/**
 * Firmware (ADR 0017): choose the board and the firmware, try it without
 * writing, flash it. The core refuses whatever this page does.
 */
const { t } = useI18n()
const firmware = useFirmwareStore()
const gcs = useGcsStore()

onMounted(() => {
  firmware.pageOpen = true
  void firmware.open()
})
onBeforeUnmount(() => (firmware.pageOpen = false))

const locked = computed(() => firmware.status.state !== 'idle' || firmware.preparing)

// Until the flash message is read the page is locked. A disabled control gives
// no click, so the page takes it (`pointer-events: none`) and looks what is there.
const hasMessage = computed(() => firmware.status.state !== 'idle')
const progress = ref<InstanceType<typeof FlashProgress> | null>(null)
function onPageClick(event: MouseEvent) {
  // A button that works, such as Stop, is not a locked one.
  if (!hasMessage.value || (event.target as Element).closest('button, a, input')) return
  const page = event.currentTarget as HTMLElement
  const onLocked = [...page.querySelectorAll(':disabled')].some((el) => {
    const r = el.getBoundingClientRect()
    return (
      event.clientX >= r.left &&
      event.clientX <= r.right &&
      event.clientY >= r.top &&
      event.clientY <= r.bottom
    )
  })
  if (onLocked) void progress.value?.remind()
}

// ---- board --------------------------------------------------------------------
function vehicleText(port: SerialPortInfo) {
  return vehiclesOnPort(port.name, gcs.links, gcs.vehicles)
    .map((v) =>
      t('firmware.board.vehicleOnPort', {
        id: v.system_id,
        class: t(`vehicle.class.${v.class}`),
        version: v.firmware_version ?? '—',
        armed: t(v.armed ? 'firmware.board.vehicleArmed' : 'firmware.board.vehicleDisarmed'),
      }),
    )
    .join(' ')
}

// ---- firmware -----------------------------------------------------------------
const sources = computed<{ value: FirmwareSource; label: string }[]>(() => [
  { value: 'ardupilot', label: t('firmware.file.ardupilot') },
  { value: 'file', label: t('firmware.file.own') },
])
const listDate = computed(() => {
  const at = firmware.list?.fetched_unix_s ?? null
  return t('firmware.file.listDate', { date: dateTime(at === null ? null : at * 1000) })
})
const boardHint = computed(() => {
  const suggested = firmware.suggestion
  if (!suggested || suggested.platform !== firmware.board?.platform) return t('firmware.file.byHand')
  const by = t(suggested.by === 'vehicle' ? 'firmware.file.byVehicle' : 'firmware.file.byUsb')
  return suggested.others.length > 0
    ? `${by} ${t('firmware.file.variants', { names: suggested.others.join(', ') })}`
    : by
})
const vehicleOptions = computed(() =>
  firmware.vehicles.map((v) => ({ value: v, label: t(`firmware.vehicle.${v}`) })),
)
const versionOptions = computed(() =>
  firmware.versions.map((r) => ({
    value: r.path,
    label: t(`firmware.channel.${r.channel}`, { version: r.version }),
  })),
)
const vehicle = computed({
  get: () => firmware.vehicle ?? undefined,
  set: (v: FirmwareVehicle | undefined) => (firmware.pickedVehicle = v ?? null),
})
const version = computed({
  get: () => firmware.release?.path,
  set: (path: string | undefined) => (firmware.pickedPath = path ?? null),
})
const facts = computed(() => {
  const f = firmware.file
  if (!f) return []
  return [
    { key: 'name', value: f.file_name },
    { key: 'forBoard', value: firmware.fileFor },
    { key: 'size', value: fileSize(f.image_bytes + f.ext_image_bytes) },
    { key: 'commit', value: f.git_sha?.slice(0, 8) ?? '—' },
  ]
})

// ---- flash --------------------------------------------------------------------
const blockerText = computed(() => {
  const why = firmware.blocker
  if (!why) return ''
  if (why !== 'wrong_board') return t(`firmware.flash.blocker.${why}`)
  return t('firmware.flash.blocker.wrong_board', {
    firmware: firmware.fileFor,
    board: firmware.boardName(firmware.target?.board_id ?? 0),
  })
})
/** Said to screen readers. It has to be on the page before the words change. */
const spoken = computed(() => {
  const s = firmware.status
  if (s.state === 'running') return t(s.replug ? 'firmware.flash.replug' : `firmware.stage.${s.stage}`)
  if (s.state === 'cancelled') return t('firmware.cancelled')
  if (s.state === 'idle') return ''
  const { title, lines } = s.state === 'done' ? firmware.doneText(s) : firmware.failedText(s)
  return [title, ...lines].join('. ')
})
/** The DFU files are named only for the board at hand, never for another one. */
const recoveryRelease = computed(() => {
  const r = firmware.source === 'ardupilot' ? firmware.release : null
  const id = firmware.target?.board_id ?? null
  return r && (id === null || id === r.board_id) ? r : null
})
const testOpen = ref(false)
const flashOpen = ref(false)
watch(
  () => firmware.confirmKey,
  () => (testOpen.value = false),
)
</script>

<template>
  <div
    class="flex flex-col gap-6"
    :class="{ '[&_:disabled]:pointer-events-none': hasMessage }"
    data-testid="firmware-page"
    @click="onPageClick"
  >
    <SettingsPageHeader
      :title="t('settings.categories.firmware.title')"
      :description="t('settings.categories.firmware.description')"
    />

    <SettingsCard :title="t('firmware.board.title')" :description="t('firmware.board.description')">
      <template #actions>
        <AppButton :loading="gcs.loadingPorts" :disabled="locked" @click="gcs.refreshPorts()">
          <template v-if="!gcs.loadingPorts" #icon><RefreshCw class="size-4" aria-hidden="true" /></template>
          {{ t('firmware.board.refresh') }}
        </AppButton>
      </template>
      <fieldset :disabled="locked" class="m-0 flex flex-col gap-1 border-0 p-0">
        <legend class="sr-only">{{ t('firmware.board.group') }}</legend>
        <label
          v-for="p in firmware.ports"
          :key="p.name"
          class="flex min-h-14 cursor-pointer items-center gap-3 rounded-sm px-3 py-2 hover:bg-surface-2"
          :class="firmware.port === p.name ? 'bg-surface-2' : ''"
        >
          <input
            type="radio"
            name="firmware-port"
            class="size-5 shrink-0 accent-[var(--accent)]"
            :checked="firmware.port === p.name"
            :data-testid="`firmware-port-${p.name}`"
            @change="firmware.pickedPort = p.name"
          />
          <span class="flex min-w-0 flex-col">
            <span class="text-body-sm font-medium">{{ p.product ?? t('firmware.board.unnamed') }}</span>
            <span class="flex flex-wrap gap-x-4 text-caption text-fg-muted [overflow-wrap:anywhere]">
              <span class="font-mono">{{ p.name }}</span>
              <span v-if="vehicleText(p)">{{ vehicleText(p) }}</span>
            </span>
          </span>
        </label>
        <label
          class="flex min-h-14 cursor-pointer items-center gap-3 rounded-sm px-3 py-2 hover:bg-surface-2"
          :class="firmware.port === null ? 'bg-surface-2' : ''"
        >
          <input
            type="radio"
            name="firmware-port"
            class="size-5 shrink-0 accent-[var(--accent)]"
            :checked="firmware.port === null"
            data-testid="firmware-port-wait"
            @change="firmware.pickedPort = null"
          />
          <span class="flex min-w-0 flex-col">
            <span class="text-body-sm font-medium">{{ t('firmware.board.wait') }}</span>
            <span class="text-caption text-fg-muted">{{ t('firmware.board.waitHint') }}</span>
          </span>
        </label>
      </fieldset>
    </SettingsCard>

    <SettingsCard :title="t('firmware.file.title')">
      <template #actions>
        <fieldset :disabled="locked" class="m-0 border-0 p-0">
          <SegmentedControl
            v-model="firmware.source"
            :options="sources"
            :label="t('firmware.file.source')"
            size="sm"
          />
        </fieldset>
      </template>

      <template v-if="firmware.source === 'ardupilot'">
        <StateView
          v-if="!firmware.list"
          :kind="firmware.listError ? 'error' : 'empty'"
          :title="t('firmware.file.noList')"
          :description="
            firmware.listError ? firmware.errorText(firmware.listError) : t('firmware.file.noListHint')
          "
          compact
        >
          <AppButton
            variant="primary"
            :loading="firmware.listBusy"
            data-testid="firmware-get-list"
            @click="firmware.updateList()"
          >
            {{ t('firmware.file.getList') }}
          </AppButton>
        </StateView>
        <fieldset v-else :disabled="locked" class="m-0 flex min-w-0 flex-col gap-4 border-0 p-0">
          <BoardTypePicker
            :boards="firmware.boards"
            :value="firmware.board?.platform ?? null"
            :hint="boardHint"
            @pick="firmware.pickedPlatform = $event"
          />
          <div class="grid grid-cols-2 gap-4">
            <SelectField
              v-model="vehicle"
              :label="t('firmware.file.vehicle')"
              :options="vehicleOptions"
              :placeholder="t('firmware.file.choose')"
            />
            <SelectField
              v-model="version"
              :label="t('firmware.file.version')"
              :options="versionOptions"
              :placeholder="t('firmware.file.choose')"
            />
          </div>
          <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <AppButton
              :variant="firmware.file ? 'secondary' : 'primary'"
              :loading="firmware.preparing"
              :disabled="!firmware.release || firmware.listBusy || locked"
              data-testid="firmware-download"
              @click="firmware.download()"
            >
              <template v-if="!firmware.preparing" #icon
                ><Download class="size-4" aria-hidden="true"
              /></template>
              {{ t('firmware.file.download') }}
            </AppButton>
            <div class="flex items-center gap-2">
              <span class="text-caption text-fg-muted">{{ listDate }}</span>
              <AppButton
                variant="ghost"
                :loading="firmware.listBusy"
                :disabled="locked"
                data-testid="firmware-refresh-list"
                @click="firmware.updateList()"
              >
                {{ t('firmware.file.refreshList') }}
              </AppButton>
            </div>
          </div>
          <p v-if="firmware.listError" class="m-0 text-body-sm text-bad" role="alert">
            {{ firmware.errorText(firmware.listError) }}
          </p>
        </fieldset>
      </template>
      <div v-else class="flex flex-wrap items-center gap-x-4 gap-y-2">
        <AppButton
          :variant="firmware.file ? 'secondary' : 'primary'"
          :loading="firmware.preparing"
          :disabled="locked"
          data-testid="firmware-pick"
          @click="firmware.pickFile()"
        >
          <template v-if="!firmware.preparing" #icon
            ><FolderOpen class="size-4" aria-hidden="true"
          /></template>
          {{ t('firmware.file.pick') }}
        </AppButton>
        <span class="text-caption text-fg-muted">{{ t('firmware.file.pickHint') }}</span>
      </div>

      <div class="flex min-h-24 flex-col justify-center rounded-md bg-surface-2 px-4 py-3" aria-live="polite">
        <div v-if="firmware.file" class="flex flex-col gap-2" data-testid="firmware-ready">
          <span class="flex items-center gap-2 text-body-sm font-semibold text-ok">
            <CircleCheck class="size-4" aria-hidden="true" />{{ t('firmware.file.ready') }}
          </span>
          <dl class="m-0 flex flex-wrap gap-x-8 gap-y-1 text-body-sm">
            <div v-for="fact in facts" :key="fact.key" class="flex min-w-0 flex-col">
              <dt class="text-caption text-fg-muted">{{ t(`firmware.file.${fact.key}`) }}</dt>
              <dd class="m-0 [overflow-wrap:anywhere]">{{ fact.value }}</dd>
            </div>
          </dl>
        </div>
        <p
          v-else-if="firmware.fileError"
          class="m-0 text-body-sm text-bad"
          role="alert"
          data-testid="firmware-file-error"
        >
          {{ firmware.errorText(firmware.fileError) }}
        </p>
        <div v-else class="flex flex-col gap-0.5 text-body-sm">
          <span class="font-medium">{{ t('firmware.file.none') }}</span>
          <span class="text-fg-muted">{{
            t(firmware.source === 'file' ? 'firmware.file.noneFile' : 'firmware.file.noneArdupilot')
          }}</span>
        </div>
      </div>
    </SettingsCard>

    <SettingsCard :title="t('firmware.flash.title')" :description="t('firmware.flash.description')">
      <template #actions>
        <AppButton :disabled="!firmware.canFlash" data-testid="firmware-test" @click="testOpen = true">
          {{ t('firmware.flash.test') }}
        </AppButton>
        <AppButton
          variant="danger"
          :disabled="!firmware.canFlash"
          data-testid="firmware-flash"
          @click="flashOpen = true"
        >
          {{ t('firmware.flash.start') }}
        </AppButton>
      </template>
      <p class="sr-only" role="status">{{ spoken }}</p>
      <FlashProgress v-if="hasMessage" ref="progress" />
      <WarningNote
        v-else-if="blockerText"
        :title="t('firmware.flash.blocker.title')"
        data-testid="firmware-blocker"
      >
        {{ blockerText }}
      </WarningNote>
    </SettingsCard>

    <RecoveryCard :release="recoveryRelease" />

    <ConfirmDialog
      v-model:open="testOpen"
      :title="t('firmware.testDialog.title')"
      :description="t('firmware.testDialog.description')"
      :confirm-label="t('firmware.testDialog.confirm')"
      @confirm="firmware.flash(true)"
    />
    <FlashDialog v-model:open="flashOpen" />
  </div>
</template>
