<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  AppButton,
  ConfirmDialog,
  NumberField,
  SelectField,
  SwitchField,
  TextField,
  useToastStore,
} from '@/ui'
import { useSettingsStore } from '@/stores/settings'
import { clearTileCache, tileCacheInfo, type MapLayer, type TileCacheInfo } from '@/services/gcsApi'
import { errorMessage } from '@/services/settingsApi'
import SettingsCard from '../shared/SettingsCard.vue'
import OfflineAreas from './OfflineAreas.vue'

/**
 * Preferences › Map: base layer, offline areas, a custom tile source (draft with Save /
 * Revert), and the size of the on-disk tile cache.
 */
const { t } = useI18n()
const store = useSettingsStore()
const toasts = useToastStore()

/** Limits of the tile cache size, in MB. */
const CACHE_MIN_MB = 64
const CACHE_MAX_MB = 32768
const MAX_ZOOM_LIMIT = 22

const layerOptions = computed(() => {
  const list: { value: MapLayer; label: string }[] = [
    { value: 'osm', label: t('map.layers.osm') },
    { value: 'sentinel2016', label: t('map.layers.sentinel2016') },
    { value: 'offline', label: t('map.layers.offline') },
    { value: 'plain', label: t('map.layers.plain') },
  ]
  if (store.settings.map_custom_source) {
    list.push({ value: 'custom', label: store.settings.map_custom_source.name })
  }
  return list
})
const layer = computed({
  get: () => store.settings.map_layer,
  set: (value: MapLayer) => void store.update({ map_layer: value }),
})

// ---- custom source draft ----------------------------------------------------
const emptyDraft = () => ({
  name: '',
  url_template: '',
  attribution: '',
  max_zoom: 19 as number | null,
  cache: true,
})
const draft = reactive(emptyDraft())
function resetDraft() {
  const saved = store.settings.map_custom_source
  Object.assign(draft, saved ? { ...saved } : emptyDraft())
}
// By value: every saved setting makes a new object, and must not empty what is being typed.
watch(() => JSON.stringify(store.settings.map_custom_source), resetDraft, { immediate: true })

const errors = computed(() => {
  const url = draft.url_template.trim()
  return {
    name: draft.name.trim() ? undefined : t('preferences.map.custom.nameRequired'),
    url:
      /^https?:\/\//.test(url) && ['{z}', '{x}', '{y}'].every((p) => url.includes(p))
        ? undefined
        : t('preferences.map.custom.urlInvalid'),
    attribution: draft.attribution.trim() ? undefined : t('preferences.map.custom.attributionRequired'),
    maxZoom:
      draft.max_zoom !== null &&
      Number.isInteger(draft.max_zoom) &&
      draft.max_zoom >= 1 &&
      draft.max_zoom <= MAX_ZOOM_LIMIT
        ? undefined
        : t('preferences.map.custom.maxZoomInvalid', { max: MAX_ZOOM_LIMIT }),
  }
})
const draftValid = computed(() => Object.values(errors.value).every((e) => e === undefined))
const draftDirty = computed(() => {
  const saved = store.settings.map_custom_source ?? emptyDraft()
  return (
    draft.name !== saved.name ||
    draft.url_template !== saved.url_template ||
    draft.attribution !== saved.attribution ||
    draft.max_zoom !== saved.max_zoom ||
    draft.cache !== saved.cache
  )
})
const showErrors = ref(false)

async function saveCustom() {
  showErrors.value = true
  if (!draftValid.value || draft.max_zoom === null) return
  await store.update({
    map_custom_source: {
      name: draft.name.trim(),
      url_template: draft.url_template.trim(),
      attribution: draft.attribution.trim(),
      max_zoom: draft.max_zoom,
      cache: draft.cache,
    },
    map_layer: 'custom',
  })
  showErrors.value = false
}

async function removeCustom() {
  await store.update({
    map_custom_source: null,
    map_layer: store.settings.map_layer === 'custom' ? 'osm' : store.settings.map_layer,
  })
}

// ---- cache ---------------------------------------------------------------------
const cacheMb = ref<number | null>(store.settings.tile_cache_mb)
watch(
  () => store.settings.tile_cache_mb,
  (value) => (cacheMb.value = value),
)
const cacheError = computed(() =>
  cacheMb.value === null || cacheMb.value < CACHE_MIN_MB || cacheMb.value > CACHE_MAX_MB
    ? t('preferences.map.cacheSizeInvalid', { min: CACHE_MIN_MB, max: CACHE_MAX_MB })
    : undefined,
)
/** Saves a valid size shortly after the last change (the stepper fires often). */
const SAVE_DELAY_MS = 600
let saveTimer: ReturnType<typeof setTimeout> | null = null
watch(cacheMb, () => {
  if (saveTimer !== null) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    saveTimer = null
    if (cacheError.value || cacheMb.value === null || cacheMb.value === store.settings.tile_cache_mb) return
    void store.update({ tile_cache_mb: Math.round(cacheMb.value) })
  }, SAVE_DELAY_MS)
})

const info = ref<TileCacheInfo | null>(null)
const clearOpen = ref(false)
const usage = computed(() => {
  if (!info.value) return '—'
  const mb = (info.value.bytes ?? 0) / (1024 * 1024)
  return t('preferences.map.cacheUsage', { mb: mb.toFixed(mb < 10 ? 1 : 0), files: info.value.files })
})
async function refreshInfo() {
  try {
    info.value = await tileCacheInfo()
  } catch (error) {
    console.error('tile cache info', error)
  }
}
async function clearCache() {
  try {
    await clearTileCache()
    toasts.push({ tone: 'ok', title: t('preferences.map.cacheCleared') })
  } catch (error) {
    toasts.push({
      tone: 'bad',
      title: t('preferences.map.cacheClearFailed'),
      description: errorMessage(error),
    })
  }
  await refreshInfo()
}
onMounted(refreshInfo)
</script>

<template>
  <div class="flex flex-col gap-5" data-testid="map-preferences">
    <div class="grid gap-5 xl:grid-cols-2">
      <SettingsCard :title="t('preferences.map.layer')" :description="t('preferences.map.layerHint')">
        <SelectField
          v-model="layer"
          :label="t('preferences.map.layer')"
          hide-label
          :options="layerOptions"
          class="max-w-sm"
        />
      </SettingsCard>
      <SettingsCard :title="t('preferences.map.cache')" :description="t('preferences.map.cacheHint')">
        <div class="grid grid-cols-[12rem_minmax(0,1fr)] items-end gap-3">
          <NumberField
            v-model="cacheMb"
            :label="t('preferences.map.cacheSize')"
            :unit="t('units.mb')"
            :min="CACHE_MIN_MB"
            :max="CACHE_MAX_MB"
            :step="256"
            :error="cacheError"
          />
          <div class="flex min-h-hit items-center gap-3">
            <span class="tabular text-body-sm text-fg-muted" data-testid="cache-usage">{{ usage }}</span>
            <AppButton :disabled="!info" @click="clearOpen = true">{{
              t('preferences.map.clearCache')
            }}</AppButton>
          </div>
        </div>
      </SettingsCard>
    </div>

    <OfflineAreas />

    <SettingsCard :title="t('preferences.map.custom.title')" :description="t('preferences.map.custom.hint')">
      <div class="grid grid-cols-[minmax(0,1fr)_8rem] gap-3">
        <TextField
          v-model="draft.name"
          :label="t('preferences.map.custom.name')"
          :error="showErrors ? errors.name : undefined"
        />
        <NumberField
          v-model="draft.max_zoom"
          :label="t('preferences.map.custom.maxZoom')"
          :min="1"
          :max="MAX_ZOOM_LIMIT"
          :error="showErrors ? errors.maxZoom : undefined"
        />
      </div>
      <TextField
        v-model="draft.url_template"
        :label="t('preferences.map.custom.url')"
        placeholder="https://example.com/tiles/{z}/{x}/{y}.png"
        :error="showErrors ? errors.url : undefined"
      />
      <TextField
        v-model="draft.attribution"
        :label="t('preferences.map.custom.attribution')"
        :error="showErrors ? errors.attribution : undefined"
      />
      <SwitchField
        v-model="draft.cache"
        :label="t('preferences.map.custom.cache')"
        :description="t('preferences.map.custom.cacheHint')"
      />
      <div class="flex min-h-hit items-center gap-2">
        <AppButton variant="primary" :disabled="!draftDirty" @click="saveCustom">{{
          t('common.save')
        }}</AppButton>
        <AppButton variant="ghost" :disabled="!draftDirty" @click="resetDraft">{{
          t('common.revert')
        }}</AppButton>
        <AppButton v-if="store.settings.map_custom_source" variant="ghost" @click="removeCustom">
          {{ t('preferences.map.custom.remove') }}
        </AppButton>
        <span class="text-caption text-warn" :class="{ invisible: !draftDirty }">{{
          t('common.unsaved')
        }}</span>
      </div>
    </SettingsCard>

    <ConfirmDialog
      v-model:open="clearOpen"
      :title="t('preferences.map.clearDialog.title')"
      :description="t('preferences.map.clearDialog.description')"
      :confirm-label="t('preferences.map.clearCache')"
      @confirm="clearCache"
    />
  </div>
</template>
