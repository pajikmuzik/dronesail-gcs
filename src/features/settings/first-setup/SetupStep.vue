<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { ArrowLeft, ArrowRight } from '@lucide/vue'
import { AppButton } from '@/ui'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import SetupUnsuitable from './SetupUnsuitable.vue'
import StatePill from './StatePill.vue'
import { STEP_IDS, type StepId } from './stepState'
import { useFirstSetup } from './useFirstSetup'

/**
 * One step of the guide (ADR 0029): what is checked and how it stands, then
 * the step's cards, then the way to the next step.
 */
const props = defineProps<{ step: StepId }>()
const { t } = useI18n()
const router = useRouter()
const { steps, loaded, unsuitable, confirm } = useFirstSetup()

const checks = computed(() => steps.value.find((s) => s.id === props.step)?.checks ?? [])
const index = computed(() => STEP_IDS.indexOf(props.step))
const open = (tab: string) => void router.push({ name: 'settings', params: { category: 'first-setup', tab } })
const previous = computed(() => STEP_IDS[index.value - 1] ?? 'overview')
const next = computed(() => STEP_IDS[index.value + 1] ?? 'overview')
</script>

<template>
  <ParamsReady>
    <SetupUnsuitable v-if="unsuitable" :reason="unsuitable" />
    <div v-else class="flex flex-col gap-5" :data-testid="`first-setup-${step}`">
      <SettingsCard :title="t('firstSetup.checks')">
        <p v-if="!loaded" class="m-0 text-body-sm text-fg-muted" role="status" data-testid="checks-unknown">
          {{ t('firstSetup.notLive') }}
        </p>
        <ul v-else class="m-0 flex list-none flex-col p-0">
          <li
            v-for="c in checks"
            :key="c.id"
            class="grid min-h-14 grid-cols-[11rem_minmax(0,1fr)_10rem] items-center gap-4 border-b border-line py-2 last:border-0"
            :data-testid="`check-${c.id}`"
            :data-state="c.state"
          >
            <StatePill :state="c.state" />
            <span class="flex min-w-0 flex-col">
              <span class="text-body-sm font-semibold">{{ t(`firstSetup.check.${c.id}.title`) }}</span>
              <span class="text-body-sm text-fg-muted">{{
                t(`firstSetup.check.${c.id}.${c.reason}`, c.args ?? {})
              }}</span>
            </span>
            <AppButton
              v-if="c.confirm"
              block
              :data-testid="`confirm-${c.confirm}`"
              @click="confirm(c.confirm, c.state !== 'done')"
            >
              {{ t(c.state === 'done' ? 'firstSetup.takeBack' : 'firstSetup.confirm') }}
            </AppButton>
          </li>
        </ul>
      </SettingsCard>

      <slot />

      <nav class="flex justify-between gap-3" :aria-label="t('firstSetup.navLabel')">
        <AppButton data-testid="first-setup-previous" @click="open(previous)">
          <template #icon><ArrowLeft class="size-4" aria-hidden="true" /></template>
          {{ t(`settings.tabs.firstSetup.${previous}.title`) }}
        </AppButton>
        <AppButton variant="primary" data-testid="first-setup-next" @click="open(next)">
          <template #icon><ArrowRight class="size-4" aria-hidden="true" /></template>
          {{ t(`settings.tabs.firstSetup.${next}.title`) }}
        </AppButton>
      </nav>
    </div>
  </ParamsReady>
</template>
