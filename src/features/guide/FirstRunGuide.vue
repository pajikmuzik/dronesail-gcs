<script setup lang="ts">
import { computed, onMounted, ref, watch, type Component } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { AppButton, AppDialog } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'
import GuideConnect from './GuideConnect.vue'
import GuideCheck from './GuideCheck.vue'
import GuidePlaces from './GuidePlaces.vue'

/**
 * Three short steps for somebody who opens the app for the first time. It
 * opens by itself once, over Live and after the safety notice, and again from Preferences. It would
 * cover the emergency stop, so it never opens while a vehicle is armed and
 * closes at once when one arms.
 */
const { t } = useI18n()
const route = useRoute()
const ui = useUiStore()
const gcs = useGcsStore()
const settings = useSettingsStore()

const STEPS: { id: 'connect' | 'check' | 'places'; view: Component }[] = [
  { id: 'connect', view: GuideConnect },
  { id: 'check', view: GuideCheck },
  { id: 'places', view: GuidePlaces },
]
const index = ref(0)
const step = computed(() => STEPS[index.value]!)
const last = computed(() => index.value === STEPS.length - 1)

const armed = computed(() => gcs.vehicles.some((v) => v.armed))

/** Closed by the user in any way: it does not open by itself again. */
const open = computed({
  get: () => ui.guideOpen && !armed.value,
  set: (value) => {
    ui.guideOpen = value
    if (!value && !settings.settings.first_run_guide_done)
      void settings.update({ first_run_guide_done: true })
  },
})
watch(armed, (value) => {
  if (value) ui.guideOpen = false
})
watch(
  () => ui.guideOpen,
  (value) => {
    if (value) index.value = 0
  },
)

function openOnce() {
  if (
    settings.loaded &&
    settings.settings.safety_notice_accepted &&
    !settings.settings.first_run_guide_done &&
    route.meta.mode === 'live' &&
    !armed.value
  )
    ui.guideOpen = true
}
onMounted(openOnce)
watch(() => settings.settings.safety_notice_accepted, openOnce)

function next() {
  if (last.value) open.value = false
  else index.value++
}
</script>

<template>
  <AppDialog
    v-model:open="open"
    width="lg"
    :title="t(`guide.${step.id}.title`)"
    :description="t('guide.progress', { step: index + 1, steps: STEPS.length })"
  >
    <!-- As tall as the tallest step, so the buttons stay where they are. -->
    <div class="min-h-[23.5rem]" :data-testid="`guide-${step.id}`">
      <component :is="step.view" @leave="open = false" />
    </div>
    <template #footer>
      <AppButton v-if="!last" variant="ghost" class="mr-auto" data-testid="guide-skip" @click="open = false">
        {{ t('guide.skip') }}
      </AppButton>
      <AppButton v-if="index > 0" class="min-w-24" data-testid="guide-back" @click="index--">
        {{ t('guide.back') }}
      </AppButton>
      <AppButton variant="primary" class="min-w-24" data-testid="guide-next" @click="next">
        {{ last ? t('guide.done') : t('guide.next') }}
      </AppButton>
    </template>
  </AppDialog>
</template>
