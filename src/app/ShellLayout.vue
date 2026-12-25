<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import MapRegion from './MapRegion.vue'
import VehicleLayer from '@/features/live/VehicleLayer.vue'
import MissionLayer from '@/features/plan/MissionLayer.vue'
import Dock from './Dock.vue'
import FirstRunGuide from '@/features/guide/FirstRunGuide.vue'
import SafetyNotice from '@/features/guide/SafetyNotice.vue'
import { useShortcuts } from './useShortcuts'
import { useUiStore } from '@/stores/ui'
import { DEFAULT_CATEGORY } from '@/features/settings/categories'
import { logsRoute } from '@/features/logs/logRoute'
import { mapPreferencesRoute } from '@/features/maparea/areaRoute'
import { useLogViewStore } from '@/stores/logView'
import { useTuneStore } from '@/stores/tune'

/**
 * App shell: a CSS grid with an optional left panel, the shared map and an
 * optional right panel, plus the floating dock (centred on the page). The log
 * view has its plots left, a smaller map right and its timeline below both.
 * Settings renders as a layer above the grid, so the map stays mounted
 * underneath, at its size.
 */
const route = useRoute()
const router = useRouter()
const ui = useUiStore()
// Follows a tune on every page: the gains from before it are known only when it begins.
useTuneStore()

const mode = computed(() => route.meta.mode)
/** The log view and the area screen use the map for something else. */
const borrowed = computed(() => mode.value === 'log' || mode.value === 'area')
const has = (view: 'left' | 'right') => route.matched.some((r) => r.components?.[view])
/**
 * The columns beside the map. Settings has none of its own and keeps those
 * from before: the map under it must not change its size, which would show it
 * across the whole window for a moment and build its picture anew.
 */
const beside = ref({ left: true, right: true })
watch(
  () => route.fullPath,
  () => {
    if (mode.value !== 'settings') beside.value = { left: has('left'), right: has('right') }
  },
  { immediate: true, flush: 'sync' },
)
const hasLeft = computed(() => beside.value.left)
const hasRight = computed(() => beside.value.right)
const hasBottom = computed(() => route.matched.some((r) => r.components?.bottom))
/** The plots of a log get more room than its map. */
const LOG_COLUMNS = 'minmax(0, 1.9fr) minmax(0, 1fr)'
const columns = computed(() => {
  if (mode.value === 'log') return LOG_COLUMNS
  return [
    hasLeft.value ? 'var(--panel-left)' : null,
    'minmax(0, 1fr)',
    hasRight.value ? 'var(--panel-right)' : null,
  ]
    .filter(Boolean)
    .join(' ')
})

watch(
  mode,
  (value) => {
    if (value === 'live' || value === 'plan') ui.lastMainMode = value
    if (value === 'settings') ui.connectOpen = false
  },
  { immediate: true },
)

function openSettings() {
  void router.push({ name: 'settings', params: { category: DEFAULT_CATEGORY } })
}

function closeSettings() {
  void router.push({ name: ui.lastMainMode })
}

useShortcuts({
  l: () => void router.push({ name: 'live' }),
  p: () => void router.push({ name: 'plan' }),
  c: () => {
    if (mode.value !== 'settings') ui.connectOpen = !ui.connectOpen
  },
  ',': (event) => {
    event.preventDefault()
    if (mode.value === 'settings') closeSettings()
    else openSettings()
  },
  Escape: () => {
    // Popovers handle their own Esc; only leave Settings,
    // a log or the area screen when nothing else is open on top of it.
    if (document.querySelector('[role="dialog"]')) return
    if (mode.value === 'settings') closeSettings()
    else if (mode.value === 'log') void router.push(logsRoute(useLogViewStore().origin))
    else if (mode.value === 'area') void router.push(mapPreferencesRoute)
  },
})
</script>

<template>
  <div class="relative h-full w-full overflow-hidden bg-canvas">
    <div
      class="grid h-full gap-3 p-3 transition-[grid-template-columns] duration-[var(--dur-slow)] ease-[var(--ease-out)]"
      :style="{
        gridTemplateColumns: columns,
        gridTemplateRows: hasBottom ? 'minmax(0, 1fr) auto' : 'minmax(0, 1fr)',
      }"
      :inert="mode === 'settings' || undefined"
      :aria-hidden="mode === 'settings' || undefined"
    >
      <!-- In a narrow window the dock is wider than the map: the lowest card of
           each side panel has the class `above-dock`. -->
      <aside v-if="hasLeft" class="min-h-0 min-w-0" :aria-label="$t('shell.leftPanel')">
        <RouterView name="left" />
      </aside>
      <main class="relative min-h-0 min-w-0">
        <MapRegion>
          <!-- Always on the map, unless something else has it; per-mode map tools come from the route. -->
          <MissionLayer :hidden="borrowed" />
          <VehicleLayer :hidden="borrowed" :covered="mode === 'settings'" />
          <RouterView name="map" />
        </MapRegion>
      </main>
      <aside v-if="hasRight" class="min-h-0 min-w-0" :aria-label="$t('shell.rightPanel')">
        <RouterView name="right" />
      </aside>
      <div v-if="hasBottom" class="col-span-full min-w-0"><RouterView name="bottom" /></div>
    </div>
    <!-- Centred on the page, not on the map cell, so it never shifts when the
         side panels change between Live and Plan. -->
    <div
      v-if="mode !== 'settings'"
      class="pointer-events-none absolute inset-x-0 bottom-7 z-[var(--z-dock)] flex justify-center"
      data-testid="dock-layer"
    >
      <div class="pointer-events-auto"><Dock /></div>
    </div>
    <RouterView v-slot="{ Component }" name="overlay">
      <!-- At once, without a fade: the side panels are already gone, and one
           would see the map alone behind it. -->
      <div v-if="Component" class="absolute inset-0 z-[var(--z-overlay)] bg-canvas">
        <component :is="Component" @close="closeSettings" />
      </div>
    </RouterView>
    <SafetyNotice />
    <FirstRunGuide />
  </div>
</template>
