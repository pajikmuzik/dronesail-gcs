<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  ChevronRight,
  Download,
  File as FileIcon,
  Folder,
  FolderPlus,
  Lock,
  PencilLine,
  RefreshCw,
  Trash2,
  Upload,
} from '@lucide/vue'
import { AppButton, ConfirmDialog, IconButton, ProgressBar, StateView } from '@/ui'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import type { VehicleFile } from '@/services/filesApi'
import { useFilesStore, type RemovalPlan, type UploadPlan } from '@/stores/files'
import { dateTime, fileSize, logTime } from '@/features/logs/logText'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import FileNameDialog from './FileNameDialog.vue'
import ScriptsNote from './ScriptsNote.vue'
import { crumbs as crumbsOf, inScripts, isReadOnly, joinPath, type Place } from './filePaths'

/**
 * Files on the vehicle over MAVLink FTP (ADR 0016). While armed, folders can
 * be looked at and nothing else: the core refuses it as well.
 */
const { t } = useI18n()
const files = useFilesStore()

const armed = computed(() => files.vehicle?.armed ?? false)
const stale = computed(() => files.vehicle?.stale ?? false)
const folder = computed(() => files.folder)
/** Folders can be opened. */
const canLook = computed(() => files.vehicle !== null && !stale.value && !files.occupied && !files.picking)
/** Files can be transferred and changed. */
const canWork = computed(() => canLook.value && !files.busy && !armed.value && !folder.value.reading)
const readOnly = computed(() => isReadOnly(folder.value.path))
const canChange = computed(() => canWork.value && !readOnly.value && folder.value.files !== null)

watch(
  // Two sources, not one list: a list is new at every telemetry update.
  [() => files.vehicle?.system_id, stale],
  ([systemId, silent]) => {
    if (systemId !== undefined && !silent) void files.refresh()
  },
  { immediate: true },
)

/** Opens a folder. The button that did it is gone then, so the keyboard goes on from the folder's name. */
const here = useTemplateRef<HTMLElement[]>('here')
async function go(path: string) {
  await files.open(path)
  await nextTick()
  if (document.activeElement === document.body) here.value?.[0]?.focus()
}

// ---- where ------------------------------------------------------------------
const crumbs = computed(() =>
  crumbsOf(folder.value.path).map((c) => ({ path: c.path, name: c.name ?? placeName(c.path) })),
)
function placeName(path: string) {
  const place = files.places.find((p) => p.path === path)
  return place ? t(`files.place.${place.id}`) : path
}
/** The place that holds the folder shown: the one with the longest path. */
const currentPlace = computed(() => {
  const now = `${folder.value.path.toLowerCase()}/`
  const inside = (p: Place) =>
    p.path !== null && (p.path === '/' ? now.startsWith('/') : now.startsWith(`${p.path.toLowerCase()}/`))
  return files.places.filter(inside).sort((a, b) => b.path!.length - a.path!.length)[0]?.id
})

// ---- what is there ----------------------------------------------------------
/** A terrain folder can hold thousands of files; more rows on request. */
const ROWS = 300
const shownRows = ref(ROWS)
const all = computed(() => folder.value.files ?? [])
const rows = computed(() => all.value.slice(0, shownRows.value))
const hidden = computed(() => all.value.length - rows.value.length)

const tickedPaths = ref<ReadonlySet<string>>(new Set())
/** What is ticked and still there. */
const ticked = computed(() => all.value.filter((f) => tickedPaths.value.has(f.path)))
const allTicked = computed(() => all.value.length > 0 && ticked.value.length === all.value.length)
watch([() => files.vehicle?.system_id, () => folder.value.path], () => {
  tickedPaths.value = new Set()
  shownRows.value = ROWS
})
// A new file of the same name was not ticked by anyone.
watch(
  () => folder.value.files,
  (now) => {
    if (now && tickedPaths.value.size > 0) tickedPaths.value = new Set(ticked.value.map((f) => f.path))
  },
)
function tick(file: VehicleFile, on: boolean) {
  const next = new Set(tickedPaths.value)
  if (on) next.add(file.path)
  else next.delete(file.path)
  tickedPaths.value = next
}
function tickAll(on: boolean) {
  tickedPaths.value = new Set(on ? all.value.map((f) => f.path) : [])
}

function countText(list: readonly VehicleFile[]) {
  const folderCount = list.filter((f) => f.is_dir).length
  const fileCount = list.length - folderCount
  const folderText = t('files.count.folders', { count: folderCount }, folderCount)
  const fileText = t('files.count.files', { count: fileCount }, fileCount)
  if (folderCount === 0) return fileText
  return fileCount === 0 ? folderText : t('files.count.both', { folders: folderText, files: fileText })
}
const summary = computed(() => {
  const count = ticked.value.length
  if (count === 0) return all.value.length > 0 ? countText(all.value) : ''
  // The size of a folder is not known.
  if (ticked.value.some((f) => f.size_bytes === null)) return t('files.selected', { count })
  const size = fileSize(ticked.value.reduce((sum, f) => sum + (f.size_bytes ?? 0), 0))
  return t('files.selectedSize', { count, size })
})

// ---- what runs --------------------------------------------------------------
const jobText = computed(() => {
  const job = files.job
  if (!job) return ''
  if (job.stopping) return t('files.job.stopping')
  if (job.kind === 'search')
    return t('files.job.search', { count: files.transfer?.task === 'search' ? files.transfer.done : 0 })
  return t(`files.job.${job.kind}`, { name: job.name })
})
const jobDetail = computed(() => {
  const job = files.job
  const now = files.transfer
  if (!job || job.kind === 'search') return ''
  const parts: string[] = []
  if (job.systemId !== files.vehicle?.system_id) parts.push(t('files.job.otherVehicle', { id: job.systemId }))
  if (job.count > 1) parts.push(t('files.job.nth', { index: job.index + 1, count: job.count }))
  if (job.kind !== 'change' && now?.task === job.kind) {
    // Of all files, or of this one while a size is not known.
    const total = job.bytesTotal ?? now.total
    const done = (job.bytesTotal === null ? 0 : job.bytesBefore) + now.done
    parts.push(t('files.job.bytes', { done: fileSize(done), total: fileSize(total) }))
    if (now.bytes_per_s && total !== null)
      parts.push(t('files.job.timeLeft', { time: logTime(Math.max(0, total - done) / now.bytes_per_s) }))
  } else if (job.kind === 'change' && now?.total) {
    parts.push(t('files.job.nth', { index: now.done, count: now.total }))
  }
  return parts.join(', ')
})

// ---- questions --------------------------------------------------------------
const uploadPlan = shallowRef<UploadPlan | null>(null)
const replaceOpen = useVehicleDialog()
/** Files that replace nothing. */
const unasked = computed(() =>
  uploadPlan.value ? uploadPlan.value.picks.length - uploadPlan.value.taken.length : 0,
)
async function startUpload() {
  const plan = await files.planUpload()
  if (!plan) return
  if (plan.taken.length === 0) return files.upload(plan)
  uploadPlan.value = plan
  replaceOpen.value = true
}

const removalPlan = shallowRef<RemovalPlan | null>(null)
const removalOpen = useVehicleDialog()
async function startRemoval() {
  const plan = await files.planRemoval(ticked.value)
  if (!plan || plan.systemId !== files.vehicle?.system_id) return
  removalPlan.value = plan
  removalOpen.value = true
}
const removal = computed(() => {
  const plan = removalPlan.value
  if (!plan) return { title: '', text: '', lines: [] as string[], more: 0 }
  const { picked, inside } = plan
  const lines = picked.slice(0, LISTED).map((item) => {
    if (!item.is_dir) return item.name
    const within = inside.filter((f) => f.path.startsWith(`${item.path}/`))
    return within.length === 0
      ? t('files.dialog.deleteEmptyFolder', { name: item.name })
      : t('files.dialog.deleteFolder', { name: item.name, what: countText(within) })
  })
  const single = picked.length === 1 && inside.length === 0
  return {
    title: single
      ? t('files.dialog.deleteTitle.one', { name: picked[0]!.name })
      : t('files.dialog.deleteTitle.many', { what: countText([...picked, ...inside]) }),
    text: single ? t('files.dialog.deleteTextOne') : t('files.dialog.deleteText'),
    lines: single ? [] : lines,
    more: picked.length - lines.length,
  }
})
/** Names listed in a question; the rest is counted. */
const LISTED = 12

const names = computed(() => new Set(all.value.map((f) => f.name.toLowerCase())))
const renaming = shallowRef<{ systemId: number; file: VehicleFile } | null>(null)
const renameOpen = useVehicleDialog()
function startRename() {
  const file = ticked.value[0]
  if (!file || !files.vehicle) return
  renaming.value = { systemId: files.vehicle.system_id, file }
  renameOpen.value = true
}
async function rename(name: string) {
  const now = renaming.value
  return now ? files.rename(now.systemId, now.file, name) : null
}

const folderFor = shallowRef<{ systemId: number; path: string } | null>(null)
const folderOpen = useVehicleDialog()
function startFolder() {
  if (!files.vehicle) return
  folderFor.value = { systemId: files.vehicle.system_id, path: folder.value.path }
  folderOpen.value = true
}
async function makeFolder(name: string) {
  const now = folderFor.value
  return now ? files.createFolder(now.systemId, joinPath(now.path, name)) : null
}

/** The scripts folder does not exist until scripting was on once. */
const missingScripts = computed(() => folder.value.problem?.missing && inScripts(`${folder.value.path}/`))
const makeProblem = ref<string | null>(null)
async function makeThisFolder() {
  if (!files.vehicle) return
  makeProblem.value = await files.createFolder(files.vehicle.system_id, folder.value.path)
}
watch([() => files.vehicle?.system_id, () => folder.value.path], () => (makeProblem.value = null))
</script>

<template>
  <SettingsCard v-if="!files.vehicle">
    <StateView :title="t('files.noVehicleTitle')" :description="t('files.noVehicle')" />
  </SettingsCard>
  <template v-else>
    <WarningNote v-if="armed" :title="t('files.armedTitle')" data-testid="files-armed">
      {{ t('files.armed') }}
    </WarningNote>
    <ScriptsNote />

    <SettingsCard>
      <div class="flex flex-col gap-2">
        <div class="flex items-center justify-between gap-3">
          <nav class="flex min-w-0 flex-wrap gap-1" :aria-label="t('files.places')">
            <button
              v-for="place in files.places"
              :key="place.id"
              type="button"
              class="min-h-hit rounded-sm px-3 text-body-sm font-medium disabled:cursor-not-allowed disabled:opacity-50"
              :class="
                place.id === currentPlace
                  ? 'bg-accent-soft text-accent'
                  : 'text-fg-muted enabled:hover:bg-surface-2 enabled:hover:text-fg'
              "
              :aria-current="place.id === currentPlace ? 'true' : undefined"
              :disabled="!canLook || place.path === null"
              :data-testid="`files-place-${place.id}`"
              @click="go(place.path!)"
            >
              {{ t(`files.place.${place.id}`) }}
            </button>
          </nav>
          <IconButton
            :label="t('files.refresh')"
            class="disabled:cursor-not-allowed disabled:opacity-50"
            :disabled="!canLook || folder.reading"
            data-testid="files-refresh"
            @click="files.refresh()"
          >
            <RefreshCw class="size-4" :class="{ 'animate-spin': folder.reading }" aria-hidden="true" />
          </IconButton>
        </div>

        <div class="flex items-center justify-between gap-3 border-t border-line pt-2">
          <nav class="flex min-w-0 items-center" :aria-label="t('files.path')">
            <ol class="m-0 flex min-w-0 list-none flex-wrap items-center p-0 text-body-sm">
              <li v-for="(crumb, index) in crumbs" :key="crumb.path" class="flex min-w-0 items-center">
                <ChevronRight v-if="index > 0" class="size-4 shrink-0 text-fg-subtle" aria-hidden="true" />
                <span
                  v-if="index === crumbs.length - 1"
                  ref="here"
                  tabindex="-1"
                  class="truncate px-2 font-semibold"
                  aria-current="page"
                  data-testid="files-here"
                  >{{ crumb.name }}</span
                >
                <button
                  v-else
                  type="button"
                  class="min-h-hit min-w-hit truncate rounded-sm px-2 text-fg-muted enabled:hover:bg-surface-2 enabled:hover:text-fg disabled:opacity-50"
                  :disabled="!canLook"
                  :data-testid="`files-crumb-${index}`"
                  @click="go(crumb.path)"
                >
                  {{ crumb.name }}
                </button>
              </li>
            </ol>
          </nav>
          <span
            v-if="readOnly"
            class="flex min-h-hit shrink-0 items-center gap-2 text-body-sm text-fg-muted"
            data-testid="files-read-only"
          >
            <Lock class="size-4" aria-hidden="true" />{{ t('files.readOnly') }}
          </span>
          <div v-else class="flex shrink-0 gap-2">
            <AppButton :disabled="!canChange" data-testid="files-new-folder" @click="startFolder">
              <template #icon><FolderPlus class="size-4" aria-hidden="true" /></template>
              {{ t('files.newFolder') }}
            </AppButton>
            <AppButton
              variant="primary"
              :disabled="!canChange"
              data-testid="files-upload"
              @click="startUpload"
            >
              <template #icon><Upload class="size-4" aria-hidden="true" /></template>
              {{ t('files.upload') }}
            </AppButton>
          </div>
        </div>

        <!-- As tall with a transfer as without, so the list never jumps. -->
        <div class="flex min-h-hit items-center justify-between gap-4 border-t border-line pt-2">
          <template v-if="files.job">
            <div class="flex min-w-0 flex-1 flex-col gap-1.5" data-testid="files-job">
              <div class="tabular flex justify-between gap-4 text-caption text-fg-muted">
                <!-- The count while searching changes too often to be read out. -->
                <span class="truncate text-fg" :aria-live="files.job.kind === 'search' ? 'off' : 'polite'">{{
                  jobText
                }}</span>
                <span class="shrink-0">{{ jobDetail }}</span>
              </div>
              <ProgressBar :percent="files.percent" :label="t('files.job.progress')" />
            </div>
            <AppButton :disabled="files.job.stopping" data-testid="files-stop" @click="files.stop()">
              {{ t('files.stop') }}
            </AppButton>
          </template>
          <template v-else>
            <span class="tabular min-w-0 truncate text-body-sm text-fg-muted" data-testid="files-summary">{{
              summary
            }}</span>
            <div class="flex shrink-0 gap-2">
              <AppButton
                :disabled="!canWork || ticked.length === 0"
                data-testid="files-download"
                @click="files.download(ticked)"
              >
                <template #icon><Download class="size-4" aria-hidden="true" /></template>
                {{ t('files.download') }}
              </AppButton>
              <AppButton
                :disabled="!canChange || ticked.length !== 1"
                data-testid="files-rename"
                @click="startRename"
              >
                <template #icon><PencilLine class="size-4" aria-hidden="true" /></template>
                {{ t('files.rename') }}
              </AppButton>
              <AppButton
                :disabled="!canChange || ticked.length === 0"
                data-testid="files-delete"
                @click="startRemoval"
              >
                <template #icon><Trash2 class="size-4" aria-hidden="true" /></template>
                {{ t('files.delete') }}
              </AppButton>
            </div>
          </template>
        </div>
      </div>

      <StateView
        v-if="folder.problem?.missing"
        :title="t('files.missingTitle')"
        :description="
          makeProblem ??
          (missingScripts ? t('files.missingScripts') : t('files.missing', { path: folder.path }))
        "
        data-testid="files-missing"
      >
        <AppButton
          v-if="missingScripts"
          :disabled="!canWork || readOnly"
          data-testid="files-make-scripts"
          @click="makeThisFolder"
        >
          {{ t('files.makeFolder') }}
        </AppButton>
      </StateView>
      <StateView
        v-else-if="folder.problem"
        kind="error"
        :title="t('files.failedTitle')"
        :description="folder.problem.text"
        data-testid="files-error"
      />
      <StateView
        v-else-if="!folder.files && stale"
        :title="t('files.staleTitle')"
        :description="t('files.stale')"
      />
      <StateView v-else-if="!folder.files" kind="loading" :title="t('files.reading')" />
      <StateView
        v-else-if="rows.length === 0"
        :title="t('files.emptyTitle')"
        :description="t('files.empty')"
        data-testid="files-empty"
      />
      <table
        v-else
        class="w-full table-fixed border-collapse text-body-sm"
        :class="{ 'opacity-60': stale }"
        :aria-busy="folder.reading || undefined"
      >
        <thead>
          <tr class="border-b border-line text-left text-label text-fg-muted">
            <th scope="col" class="w-hit font-medium">
              <label class="flex size-hit cursor-pointer items-center justify-center">
                <input
                  type="checkbox"
                  class="size-5 cursor-pointer accent-[var(--accent)]"
                  :checked="allTicked"
                  :indeterminate="ticked.length > 0 && !allTicked"
                  :aria-label="t('files.tickAll')"
                  data-testid="files-tick-all"
                  @change="tickAll(($event.target as HTMLInputElement).checked)"
                />
              </label>
            </th>
            <th scope="col" class="px-2 font-medium">{{ t('files.column.name') }}</th>
            <th scope="col" class="w-24 px-2 text-right font-medium">{{ t('files.column.size') }}</th>
            <th scope="col" class="w-44 px-2 text-right font-medium">{{ t('files.column.modified') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="file in rows"
            :key="file.path"
            class="border-b border-line last:border-b-0"
            :class="{ 'bg-accent-soft': tickedPaths.has(file.path) }"
            :data-testid="`file-${file.name}`"
          >
            <td class="p-0">
              <label class="flex size-hit cursor-pointer items-center justify-center">
                <input
                  type="checkbox"
                  class="size-5 cursor-pointer accent-[var(--accent)]"
                  :checked="tickedPaths.has(file.path)"
                  :aria-label="t('files.tick', { name: file.name })"
                  @change="tick(file, ($event.target as HTMLInputElement).checked)"
                />
              </label>
            </td>
            <th scope="row" class="p-0 text-left font-medium">
              <button
                v-if="file.is_dir"
                type="button"
                class="flex min-h-hit w-full items-center gap-2.5 rounded-sm px-2 text-left font-medium enabled:hover:bg-surface-2 disabled:cursor-not-allowed"
                :disabled="!canLook"
                :aria-label="t('files.openFolder', { name: file.name })"
                @click="go(file.path)"
              >
                <Folder class="size-4 shrink-0 text-accent" aria-hidden="true" />
                <span class="truncate">{{ file.name }}</span>
              </button>
              <span v-else class="flex min-h-hit items-center gap-2.5 px-2">
                <FileIcon class="size-4 shrink-0 text-fg-subtle" aria-hidden="true" />
                <span class="truncate" :title="file.name">{{ file.name }}</span>
              </span>
            </th>
            <td class="tabular px-2 text-right" :class="{ 'text-fg-subtle': file.size_bytes === null }">
              {{ fileSize(file.size_bytes) }}
            </td>
            <td
              class="tabular px-2 text-right whitespace-nowrap"
              :class="file.modified_utc_s === null ? 'text-fg-subtle' : 'text-fg-muted'"
            >
              {{ dateTime(file.modified_utc_s === null ? null : file.modified_utc_s * 1000) }}
            </td>
          </tr>
        </tbody>
      </table>
      <AppButton
        v-if="hidden > 0 && !folder.problem"
        class="self-center"
        data-testid="files-more"
        @click="shownRows += ROWS"
      >
        {{ t('files.showMore', { count: Math.min(hidden, ROWS) }) }}
      </AppButton>
    </SettingsCard>

    <ConfirmDialog
      v-model:open="replaceOpen"
      :title="
        t(
          'files.dialog.replaceTitle',
          { count: uploadPlan?.replaced.length ?? 0 },
          uploadPlan?.replaced.length ?? 0,
        )
      "
      :description="
        t('files.dialog.replaceText', { path: uploadPlan?.folder ?? '' }, uploadPlan?.replaced.length ?? 0)
      "
      :confirm-label="t('files.dialog.replace')"
      tone="danger"
      @confirm="uploadPlan && files.upload(uploadPlan)"
    >
      <ul v-if="uploadPlan" class="m-0 list-none p-0 text-body-sm" data-testid="files-replace-list">
        <li v-for="name in uploadPlan.replaced" :key="name" class="truncate py-1 font-medium">{{ name }}</li>
        <li v-if="unasked > 0" class="py-1 text-fg-muted">
          {{ t('files.dialog.replaceFree', { count: unasked }, unasked) }}
        </li>
      </ul>
    </ConfirmDialog>
    <ConfirmDialog
      v-model:open="removalOpen"
      :title="removal.title"
      :description="removal.text"
      :confirm-label="t('files.delete')"
      tone="danger"
      @confirm="removalPlan && files.remove(removalPlan)"
    >
      <ul
        v-if="removal.lines.length > 0"
        class="m-0 list-none p-0 text-body-sm"
        data-testid="files-delete-list"
      >
        <li v-for="line in removal.lines" :key="line" class="py-1 font-medium break-words">{{ line }}</li>
        <li v-if="removal.more > 0" class="py-1 text-fg-muted">
          {{ t('files.dialog.andMore', { count: removal.more }) }}
        </li>
      </ul>
    </ConfirmDialog>
    <FileNameDialog
      v-model:open="renameOpen"
      :title="t('files.dialog.renameTitle', { name: renaming?.file.name ?? '' })"
      :confirm-label="t('files.rename')"
      :initial="renaming?.file.name ?? ''"
      :taken="names"
      :submit="rename"
    />
    <FileNameDialog
      v-model:open="folderOpen"
      :title="t('files.dialog.newFolderTitle')"
      :description="t('files.dialog.newFolderText', { path: folderFor?.path ?? '' })"
      :confirm-label="t('files.dialog.make')"
      initial=""
      :taken="names"
      :submit="makeFolder"
    />
  </template>
</template>
