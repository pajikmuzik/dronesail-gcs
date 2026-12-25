<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { Settings2 } from '@lucide/vue'
import { AppButton } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useUiStore } from '@/stores/ui'
import ConnectForm from './ConnectForm.vue'
import GcsWarnings from './GcsWarnings.vue'
import LinkCard from './LinkCard.vue'
import SavedLinks from './SavedLinks.vue'
import TlogStatus from './TlogStatus.vue'

/**
 * The simple connection view: one connection to one vehicle. Disconnected it
 * offers the form and saved connections; connected it shows that link and a
 * Disconnect button. Several links at once and forwarding to other tools are
 * advanced, and live in Settings → Connection and links.
 */
const { t } = useI18n()
const router = useRouter()
const gcs = useGcsStore()
const ui = useUiStore()

function openAdvanced() {
  ui.connectOpen = false
  void router.push({ name: 'settings', params: { category: 'connection' } })
}
</script>

<template>
  <div class="flex w-[46rem] max-w-[calc(100vw-3rem)] flex-col gap-4" data-testid="connect-popover">
    <header class="flex flex-col gap-0.5">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('connect.title') }}</h2>
      <p class="m-0 text-body-sm text-fg-muted">{{ t('connect.subtitle') }}</p>
    </header>

    <GcsWarnings />

    <template v-if="gcs.links.length">
      <section class="flex flex-col gap-2">
        <LinkCard
          v-for="link in gcs.links"
          :key="link.id"
          :link="link"
          :vehicles="gcs.vehicles"
          @disconnect="gcs.closeLink"
        />
        <TlogStatus />
      </section>
    </template>
    <template v-else>
      <ConnectForm />
      <SavedLinks />
    </template>

    <footer class="flex items-center justify-between gap-3 border-t border-line pt-3">
      <p class="m-0 text-label text-fg-subtle">{{ t('connect.advancedHint') }}</p>
      <AppButton variant="ghost" data-testid="connect-advanced" @click="openAdvanced">
        <Settings2 class="size-4" aria-hidden="true" />
        {{ t('connect.advanced') }}
      </AppButton>
    </footer>
  </div>
</template>
