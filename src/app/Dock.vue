<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Map as MapIcon, Radio, Settings } from '@lucide/vue'
import { IconButton } from '@/ui'
import ConnectButton from '@/features/connect/ConnectButton.vue'
import { DEFAULT_CATEGORY } from '@/features/settings/categories'

/**
 * Floating dock, symmetric around Connect: view toggle · Connect · Settings.
 * The toggle is one icon button showing the view it switches TO (map icon in
 * Live → Plan, live icon elsewhere → Live); L and P still jump directly.
 */
const { t } = useI18n()
const route = useRoute()
const router = useRouter()

const toggle = computed(() =>
  route.meta.mode === 'live'
    ? { target: 'plan' as const, label: t('dock.switchToPlan'), icon: MapIcon, shortcut: 'P' }
    : { target: 'live' as const, label: t('dock.switchToLive'), icon: Radio, shortcut: 'L' },
)
</script>

<template>
  <nav
    :aria-label="t('dock.ariaLabel')"
    class="flex items-center gap-2 rounded-pill bg-glass p-1.5 shadow-lg backdrop-blur-xl backdrop-saturate-150"
  >
    <IconButton
      :label="toggle.label"
      :shortcut="toggle.shortcut"
      shape="round"
      data-testid="dock-view-toggle"
      @click="router.push({ name: toggle.target })"
    >
      <component :is="toggle.icon" class="size-5" aria-hidden="true" />
    </IconButton>
    <ConnectButton />
    <IconButton
      :label="t('dock.settings')"
      shortcut=","
      shape="round"
      @click="router.push({ name: 'settings', params: { category: DEFAULT_CATEGORY } })"
    >
      <Settings class="size-5" aria-hidden="true" />
    </IconButton>
  </nav>
</template>
