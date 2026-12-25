<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Check, Layers } from '@lucide/vue'
import { AppPopover, IconButton } from '@/ui'
import { useSettingsStore } from '@/stores/settings'
import type { MapLayer } from '@/services/gcsApi'

/** Picks the map's base layer. The custom source is set up in Preferences. */
const { t } = useI18n()
const settings = useSettingsStore()
const open = ref(false)

const options = computed(() => {
  const list: { value: MapLayer; label: string; hint: string }[] = [
    { value: 'osm', label: t('map.layers.osm'), hint: t('map.layers.osmHint') },
    { value: 'sentinel2016', label: t('map.layers.sentinel2016'), hint: t('map.layers.sentinelHint') },
    { value: 'offline', label: t('map.layers.offline'), hint: t('map.layers.offlineHint') },
    { value: 'plain', label: t('map.layers.plain'), hint: t('map.layers.plainHint') },
  ]
  const custom = settings.settings.map_custom_source
  if (custom) list.push({ value: 'custom', label: custom.name, hint: t('map.layers.customHint') })
  return list
})

function pick(value: MapLayer) {
  open.value = false
  void settings.update({ map_layer: value })
}
</script>

<template>
  <AppPopover v-model:open="open" side="bottom" align="end" :label="t('map.layers.title')">
    <template #trigger>
      <IconButton
        :label="t('map.layers.title')"
        variant="secondary"
        class="bg-glass shadow-sm backdrop-blur-md"
      >
        <Layers class="size-5" aria-hidden="true" />
      </IconButton>
    </template>
    <div
      class="flex w-64 flex-col gap-1"
      role="radiogroup"
      :aria-label="t('map.layers.title')"
      data-testid="layer-switcher"
    >
      <button
        v-for="option in options"
        :key="option.value"
        type="button"
        role="radio"
        :aria-checked="settings.settings.map_layer === option.value"
        class="grid min-h-hit grid-cols-[1.25rem_minmax(0,1fr)] items-center gap-2 rounded-sm px-2 py-1.5 text-left hover:bg-surface-2"
        @click="pick(option.value)"
      >
        <Check
          class="size-4 text-accent"
          :class="{ invisible: settings.settings.map_layer !== option.value }"
          aria-hidden="true"
        />
        <span class="flex min-w-0 flex-col">
          <span class="text-body-sm font-medium">{{ option.label }}</span>
          <span class="text-caption text-fg-muted">{{ option.hint }}</span>
        </span>
      </button>
    </div>
  </AppPopover>
</template>
