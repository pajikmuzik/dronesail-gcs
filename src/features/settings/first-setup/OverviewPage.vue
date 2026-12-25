<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, useRouter } from 'vue-router'
import { ArrowRight, ChevronRight, Save } from '@lucide/vue'
import { AppButton } from '@/ui'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import SetupUnsuitable from './SetupUnsuitable.vue'
import StatePill from './StatePill.vue'
import { firstOpen, mainCheck, type Step } from './stepState'
import { useFirstSetup } from './useFirstSetup'

/** First setup › Overview: every step with its state, and the way to the first open one. */
const { t } = useI18n()
const router = useRouter()
const { steps, unsuitable, params } = useFirstSetup()

const to = (tab: string) => ({ name: 'settings', params: { category: 'first-setup', tab } })
const open = computed(() => firstOpen(steps.value))
const finished = computed(() => steps.value.filter((s) => s.state === 'done' || s.state === 'absent').length)
/** The first check that decides the state, in words. */
function why(step: Step): string {
  if (step.checks.length === 0) return t('firstSetup.notLive')
  const c = mainCheck(step)
  if (!c || step.state === 'done') return t(`settings.tabs.firstSetup.${step.id}.description`)
  const title = t(`firstSetup.check.${c.id}.title`)
  const reason = t(`firstSetup.check.${c.id}.${c.reason}`, c.args ?? {})
  return title === t(`settings.tabs.firstSetup.${step.id}.title`) ? reason : `${title}: ${reason}`
}
</script>

<template>
  <ParamsReady>
    <SetupUnsuitable v-if="unsuitable" :reason="unsuitable" />
    <div v-else class="flex flex-col gap-5" data-testid="first-setup-overview">
      <SettingsCard
        :title="t('firstSetup.progress', { done: finished, total: steps.length })"
        :description="t('firstSetup.intro')"
      >
        <template #actions>
          <AppButton :disabled="params.busy" data-testid="first-setup-save" @click="params.exportFile()">
            <template #icon><Save class="size-4" aria-hidden="true" /></template>
            {{ t('firstSetup.saveParams') }}
          </AppButton>
          <AppButton
            variant="primary"
            :disabled="!open"
            data-testid="first-setup-continue"
            @click="open && router.push(to(open.id))"
          >
            <template #icon><ArrowRight class="size-4" aria-hidden="true" /></template>
            {{ t('firstSetup.continue') }}
          </AppButton>
        </template>
        <ol class="m-0 flex list-none flex-col p-0">
          <li v-for="(s, i) in steps" :key="s.id" class="border-b border-line last:border-0">
            <RouterLink
              :to="to(s.id)"
              class="-mx-2 grid min-h-14 grid-cols-[1.5rem_minmax(0,1fr)_11rem_1.25rem] items-center gap-4 rounded-sm px-2 py-2 text-fg no-underline hover:bg-surface-2"
              :data-testid="`overview-${s.id}`"
              :data-state="s.state"
            >
              <span class="text-right text-body-sm text-fg-muted tabular-nums">{{ i + 1 }}</span>
              <span class="flex min-w-0 flex-col">
                <span class="text-body font-semibold">{{ t(`settings.tabs.firstSetup.${s.id}.title`) }}</span>
                <span class="text-body-sm text-fg-muted">{{ why(s) }}</span>
              </span>
              <StatePill :state="s.state" />
              <ChevronRight class="size-5 text-fg-subtle" aria-hidden="true" />
            </RouterLink>
          </li>
        </ol>
      </SettingsCard>
    </div>
  </ParamsReady>
</template>
