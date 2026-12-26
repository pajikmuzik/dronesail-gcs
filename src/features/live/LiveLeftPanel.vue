<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { PanelCard } from '@/ui'
import Hud from './Hud.vue'
import ActionsPanel from './ActionsPanel.vue'
import MessageList from './MessageList.vue'

/**
 * Live view, left column: HUD, flight actions, vehicle messages. The actions
 * are always laid out (disabled without a vehicle), so nothing moves when a
 * vehicle connects.
 */
const { t } = useI18n()
</script>

<template>
  <div class="grid h-full grid-rows-[minmax(8rem,min(15rem,20vh))_auto_minmax(0,1fr)] gap-3">
    <PanelCard class="p-1.5">
      <Hud />
    </PanelCard>
    <ActionsPanel />
    <PanelCard class="above-dock" :title="t('live.messages.title')">
      <MessageList />
    </PanelCard>
  </div>
</template>
