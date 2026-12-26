<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Download, FileDown, FileText, ListChecks, RotateCcw, Search, X } from '@lucide/vue'
import { AppButton, ConfirmDialog, ProgressBar, SegmentedControl, StateView } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useVehicleReboot } from '../shared/useVehicleReboot'
import ParamGroups from './ParamGroups.vue'
import ParamTable from './ParamTable.vue'
import { differsFromFile, FAVOURITES, filterParams, groupsOf, isChanged, type ParamFilter } from './paramView'

/**
 * Every parameter of the active vehicle, edited in place. Downloaded once
 * when the page opens; the core keeps it current. Each change is written on
 * its own, after the pilot confirms it in its row (ADR 0007). The page keeps
 * its chrome to one bar above and one below, so the table gets the height.
 */
const { t } = useI18n()
const params = useParamsStore()
const meta = useParamMetaStore()

const search = ref('')
const group = ref<string | null>(null)
const filter = ref<ParamFilter>('all')

const list = computed(() => params.current)
const all = computed(() => list.value?.params ?? [])
const groups = computed(() => groupsOf(all.value))
const changedCount = computed(() => all.value.filter(isChanged).length)
const differCount = computed(() => all.value.filter((p) => differsFromFile(p, params.fileValues)).length)
const favouriteCount = computed(() => all.value.filter((p) => params.favourites.has(p.name)).length)
const rows = computed(() =>
  filterParams(all.value, {
    search: search.value,
    group: group.value,
    filter: filter.value,
    favourites: params.favourites,
    file: params.fileValues,
    meta: meta.all,
  }),
)
/** What the pilot chose to see; the table scrolls back to the top only when it changes. */
const view = computed(() =>
  JSON.stringify([params.vehicle?.system_id ?? null, group.value, filter.value, search.value]),
)
// Another vehicle's list may carry no defaults, or the file was closed: show everything again.
watch([list, () => params.compared], ([l, file]) => {
  if ((l && !l.has_defaults && filter.value === 'changed') || (!file && filter.value === 'file')) {
    filter.value = 'all'
  }
})
// A group that vanished (another vehicle) must not hide every row.
watch(groups, (gs) => {
  if (group.value !== null && group.value !== FAVOURITES && !gs.some((g) => g.id === group.value)) {
    group.value = null
  }
})

const filterOptions = computed(() => [
  { value: 'all' as const, label: t('params.filter.all') },
  { value: 'changed' as const, label: t('params.filter.changed'), disabled: !list.value?.has_defaults },
  { value: 'file' as const, label: t('params.filter.file'), disabled: !params.compared },
])

async function compare() {
  if (await params.openFile()) filter.value = 'file'
}

// ---- editing ----------------------------------------------------------------
const armed = computed(() => params.vehicle?.armed ?? false)
/** No write without a live vehicle; the core also refuses during a download. */
const locked = computed(() => !params.vehicle || params.vehicle.stale || params.busy)
function write(name: string, value: number, held: boolean) {
  void params.write(name, value, { held })
}

// ---- descriptions -------------------------------------------------------------
const metaText = computed(() => {
  const info = meta.info
  if (!info) return meta.error && meta.error.kind !== 'unknown_firmware' ? t('params.meta.none') : ''
  const vehicle = t(`params.meta.vehicle.${info.vehicle}`)
  const version = meta.versionText(info.version)
  return info.source === 'bundled'
    ? t('params.meta.shipped', { vehicle, version })
    : t('params.meta.cached', { vehicle, version })
})
const firmwareText = computed(() => {
  const fw = params.vehicle?.firmware_version
  return meta.info && !meta.info.matchesFirmware && fw ? t('params.meta.mismatch', { firmware: fw }) : ''
})
const metaLine = computed(() => [metaText.value, firmwareText.value].filter(Boolean).join('; '))

// ---- reboot hint --------------------------------------------------------------
const rebootDialog = useVehicleDialog()
const { canReboot, dialogDescription: rebootDescription, reboot } = useVehicleReboot()

const progress = computed(() => {
  const tr = params.transfer
  if (!tr) return null
  const ratio = tr.total ? Math.min(0.99, tr.done / tr.total) : null
  const text =
    tr.stage === 'ftp'
      ? t('params.progress.ftp')
      : tr.total
        ? t('params.progress.list', { done: tr.done, total: tr.total })
        : t('params.progress.listStart')
  return { ratio, text }
})

const emptyText = computed(() =>
  search.value.trim()
    ? t('params.table.noMatch', { search: search.value.trim() })
    : filter.value === 'changed'
      ? t('params.table.noneChanged')
      : filter.value === 'file'
        ? t('params.table.noneDiffer')
        : group.value === FAVOURITES
          ? t('params.table.noFavourites')
          : t('params.table.empty'),
)

// No list yet: downloading (progress shows above), not downloaded, or no vehicle.
const emptyState = computed(() =>
  progress.value
    ? { title: t('params.empty.downloadingTitle'), description: t('params.empty.downloading') }
    : params.vehicle
      ? { title: t('params.empty.notLoadedTitle'), description: t('params.empty.notLoaded') }
      : { title: t('params.empty.noVehicleTitle'), description: t('params.empty.noVehicle') },
)

onMounted(() => params.ensureLoaded())
watch([() => params.vehicle?.system_id, () => params.outdated], () => params.ensureLoaded())
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-2">
    <!-- Top bar: title and counts on the left, actions on the right. To keep
         the bar on one line, Reboot and Download show their labels from
         1280 px and the file buttons (Compare, Save as .param) from 1536 px;
         below that they are icons with an accessible name. The count of
         changes that wait for a reboot sits on the button's corner, so the
         row doesn't move when it appears. -->
    <header class="flex min-h-hit shrink-0 items-center gap-3">
      <h1 class="m-0 shrink-0 text-title-sm font-semibold">
        {{ t('settings.categories.parameters.title') }}
      </h1>
      <span v-if="list" class="min-w-0 truncate text-body-sm text-fg-muted" data-testid="param-summary">
        {{ t('params.summary.count', { count: list.params.length }) }}
        <span v-if="list.has_defaults" class="text-accent">{{
          t('params.summary.changed', { count: changedCount })
        }}</span>
      </span>
      <div class="ml-auto flex shrink-0 items-center gap-2">
        <AppButton
          variant="primary"
          :disabled="!params.vehicle || params.vehicle.stale"
          :loading="params.busy"
          :aria-label="t('params.download')"
          @click="params.download()"
        >
          <Download v-if="!params.busy" class="size-4" aria-hidden="true" />
          <span class="hidden xl:inline">{{ t('params.download') }}</span>
        </AppButton>
        <AppButton
          class="relative"
          :disabled="!canReboot"
          :title="canReboot ? undefined : t('params.reboot.disarmedOnly')"
          :aria-label="
            params.pendingReboot.length > 0
              ? t('params.reboot.button', { count: params.pendingReboot.length })
              : t('flight.action.reboot')
          "
          data-testid="param-reboot"
          @click="rebootDialog = true"
        >
          <RotateCcw
            class="size-4"
            :class="params.pendingReboot.length > 0 ? 'text-warn' : ''"
            aria-hidden="true"
          />
          <span class="hidden xl:inline">{{ t('params.reboot.short') }}</span>
          <span
            v-if="params.pendingReboot.length > 0"
            class="absolute -top-1 -right-1 rounded-pill bg-warn px-1.5 text-caption font-semibold text-canvas tabular-nums"
            >{{ params.pendingReboot.length }}</span
          >
        </AppButton>
        <AppButton
          :disabled="!list"
          :aria-label="t('params.compare.button')"
          data-testid="param-compare"
          @click="compare()"
        >
          <FileText class="size-4" aria-hidden="true" />
          <span class="hidden 2xl:inline">{{ t('params.compare.button') }}</span>
        </AppButton>
        <AppButton :disabled="!list" :aria-label="t('params.export')" @click="params.exportFile()">
          <FileDown class="size-4" aria-hidden="true" />
          <span class="hidden 2xl:inline">{{ t('params.export') }}</span>
        </AppButton>
      </div>
    </header>

    <StateView v-if="!list" class="flex-1" :title="emptyState.title" :description="emptyState.description">
      <template #icon><ListChecks class="size-6 text-fg-subtle" aria-hidden="true" /></template>
    </StateView>

    <template v-else>
      <div class="flex shrink-0 items-center gap-2">
        <label class="relative flex min-w-0 flex-1 items-center">
          <span class="sr-only">{{ t('params.search') }}</span>
          <Search class="pointer-events-none absolute left-3 size-4 text-fg-subtle" aria-hidden="true" />
          <input
            v-model="search"
            type="search"
            autocomplete="off"
            spellcheck="false"
            :placeholder="t('params.searchPlaceholder')"
            class="min-h-hit w-full rounded-sm bg-surface-2 pr-3 pl-9 text-body-sm text-fg shadow-[inset_0_0_0_1px_var(--line)] placeholder:text-fg-subtle focus:shadow-[inset_0_0_0_1.5px_var(--accent)] focus:outline-none"
            data-testid="param-search"
          />
        </label>
        <SegmentedControl v-model="filter" :options="filterOptions" :label="t('params.filter.label')" />
      </div>

      <!-- Only while a file is compared: which file, how many differ, and how to stop. -->
      <div
        v-if="params.compared"
        class="flex h-9 shrink-0 items-center gap-3 rounded-sm bg-surface-2 pr-1 pl-3 text-body-sm"
        data-testid="param-compare-bar"
      >
        <FileText class="size-4 shrink-0 text-fg-muted" aria-hidden="true" />
        <span class="min-w-0 truncate">{{
          t('params.compare.file', { file: params.compared.file_name })
        }}</span>
        <span class="shrink-0 font-semibold text-warn">{{
          t('params.compare.summary', { count: differCount })
        }}</span>
        <span
          v-if="params.fileOnly.length > 0"
          class="min-w-0 truncate text-fg-muted"
          :title="params.fileOnly.join(', ')"
          >{{ t('params.compare.fileOnly', { count: params.fileOnly.length }) }}</span
        >
        <button
          type="button"
          class="ml-auto inline-flex h-9 shrink-0 items-center gap-1.5 rounded-sm px-3 text-fg-muted hover:bg-surface-3 hover:text-fg"
          @click="params.closeFile()"
        >
          <X class="size-4" aria-hidden="true" />
          {{ t('params.compare.close') }}
        </button>
      </div>

      <div
        class="grid min-h-0 flex-1 grid-cols-[9rem_minmax(0,1fr)] gap-2 xl:grid-cols-[11rem_minmax(0,1fr)]"
      >
        <ParamGroups v-model="group" :groups="groups" :total="all.length" :favourites="favouriteCount" />
        <ParamTable
          :rows="rows"
          :has-defaults="list.has_defaults"
          :empty-text="emptyText"
          :meta="meta.all"
          :favourites="params.favourites"
          :drafts="params.drafts"
          :failed="params.failed"
          :file-values="params.compared ? params.fileValues : null"
          :armed="armed"
          :writing="params.writing"
          :locked="locked"
          :view="view"
          @draft="params.setDraft"
          @write="write"
          @toggle-favourite="params.toggleFavourite"
        />
      </div>
    </template>

    <!-- Status bar, fixed height: progress or how the list was read; the descriptions in use. -->
    <footer class="flex h-8 shrink-0 items-center gap-4 text-caption text-fg-muted" aria-live="polite">
      <template v-if="progress">
        <ProgressBar
          class="w-40 shrink-0"
          :percent="progress.ratio === null ? null : progress.ratio * 100"
          :label="progress.text"
        />
        <span class="shrink-0">{{ progress.text }}</span>
      </template>
      <!-- A failed refresh keeps the old list; say so instead of how it was read. -->
      <span v-else-if="params.lastError" class="min-w-0 truncate text-bad">{{
        params.errorText(params.lastError)
      }}</span>
      <span
        v-else-if="params.refreshFailed"
        class="min-w-0 truncate text-warn"
        data-testid="param-refresh-failed"
        >{{ t('params.refreshFailed') }}</span
      >
      <span v-else-if="list" class="shrink-0">{{
        t(`params.source.${list.source}`, { duration: params.formatDuration(list.duration_ms) })
      }}</span>
      <span v-if="params.vehicle?.stale" class="shrink-0 text-warn">{{ t('params.summary.stale') }}</span>
      <span class="ml-auto flex min-w-0 items-center gap-2" data-testid="param-meta">
        <span class="min-w-0 truncate" :title="metaLine">{{ metaLine }}</span>
        <button
          v-if="meta.canDownload"
          type="button"
          class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-sm px-2 font-medium text-accent hover:bg-surface-2 disabled:opacity-60"
          :disabled="meta.downloading"
          @click="meta.download()"
        >
          <Download class="size-3.5" aria-hidden="true" />
          {{ t('params.meta.get', { version: meta.versionText(meta.info?.availableVersion ?? '') }) }}
        </button>
      </span>
    </footer>

    <ConfirmDialog
      v-model:open="rebootDialog"
      :title="t('flight.rebootDialog.title')"
      :description="rebootDescription"
      :confirm-label="t('flight.action.reboot')"
      data-testid="param-reboot-dialog"
      @confirm="reboot()"
    />
  </div>
</template>
