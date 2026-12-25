<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { CircleX, Layers, Map as MapIcon, Plug, Radio, Settings } from '@lucide/vue'

/** Step 3: what is where, with the icons the app uses. */
const { t } = useI18n()

const PLACES = [
  { id: 'live', icon: Radio, shortcut: 'L' },
  { id: 'plan', icon: MapIcon, shortcut: 'P' },
  { id: 'connect', icon: Plug, shortcut: 'C' },
  { id: 'settings', icon: Settings, shortcut: ',' },
  { id: 'layers', icon: Layers, shortcut: null },
  { id: 'estop', icon: CircleX, shortcut: null },
] as const
</script>

<template>
  <ul class="m-0 flex list-none flex-col p-0">
    <li
      v-for="place in PLACES"
      :key="place.id"
      class="grid min-h-14 grid-cols-[1.25rem_7rem_minmax(0,1fr)_2rem] items-center gap-3 border-b border-line py-2 text-body-sm last:border-b-0"
    >
      <component
        :is="place.icon"
        class="size-5"
        :class="place.id === 'estop' ? 'text-bad' : 'text-fg-muted'"
        aria-hidden="true"
      />
      <span class="font-semibold">{{ t(`guide.places.${place.id}`) }}</span>
      <span class="text-fg-muted">{{ t(`guide.places.${place.id}Text`) }}</span>
      <kbd
        v-if="place.shortcut"
        class="justify-self-end rounded-sm border border-line px-2 py-0.5 font-mono text-label text-fg-muted"
        :aria-label="t('guide.places.key', { key: place.shortcut })"
        >{{ place.shortcut }}</kbd
      >
    </li>
  </ul>
</template>
