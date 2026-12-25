<script setup lang="ts">
import { computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RefreshCw } from '@lucide/vue'
import { AppButton } from '@/ui'
import { useTuneStore } from '@/stores/tune'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SettingsCard from '../shared/SettingsCard.vue'
import { gainName, TUNE_AXES, TUNE_GAINS } from './tuneMessages'

/**
 * After a tune: the gains the drone has now beside those from before. They
 * are read from the drone again first, because the messages that say what
 * was saved can get lost.
 */
const { t } = useI18n()
const store = useTuneStore()
const { params, param } = useSetupVehicle()

// Once for each tune by itself; after a failure the pilot asks with the button.
let tried: typeof store.result = null
watch(
  [() => store.result, () => store.canCheck],
  ([result, can]) => {
    if (!result || !can || store.checked || tried === result) return
    tried = result
    void store.check()
  },
  { immediate: true },
)

const DIGITS = 4
const show = (value: number | null | undefined) =>
  value === null || value === undefined ? '—' : String(Number(value.toFixed(DIGITS)))
const rows = computed(() =>
  TUNE_AXES.map((axis) => ({
    axis,
    gains: TUNE_GAINS.map((gain) => {
      const name = gainName(axis, gain)
      const before = show(store.result?.before?.get(name))
      const now = store.checked ? show(param(name)) : '—'
      return { name, before, now, changed: store.checked && before !== '—' && before !== now }
    }),
  })),
)
const verdict = computed(() => {
  if (!store.checked) return 'unread'
  if (!store.result?.before) return 'noBefore'
  return rows.value.some((r) => r.gains.some((g) => g.changed)) ? 'changed' : 'same'
})
</script>

<template>
  <SettingsCard
    v-if="store.result"
    :title="t('quicktune.compare.title')"
    :description="t(store.result.saved ? 'quicktune.compare.saved' : 'quicktune.compare.unconfirmed')"
    data-testid="tune-compare"
  >
    <table class="tabular w-full table-fixed border-collapse text-left text-body-sm">
      <thead>
        <tr class="border-b border-line text-fg-muted">
          <th scope="col" class="w-24 py-2 font-normal">{{ t('quicktune.compare.axis') }}</th>
          <th v-for="gain in TUNE_GAINS" :key="gain" scope="col" class="py-2 font-normal">{{ gain }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="row in rows" :key="row.axis" class="border-b border-line last:border-0">
          <th scope="row" class="h-11 font-semibold">{{ t(`quicktune.axis.${row.axis}`) }}</th>
          <td
            v-for="g in row.gains"
            :key="g.name"
            :class="{ 'font-semibold': g.changed }"
            :data-testid="`gain-${g.name}`"
          >
            {{ t('quicktune.compare.change', { before: g.before, now: g.now }) }}
          </td>
        </tr>
      </tbody>
    </table>
    <div class="flex min-h-hit items-center justify-between gap-3">
      <p class="m-0 text-body-sm" role="status" :data-state="verdict" data-testid="tune-verdict">
        {{ t(`quicktune.compare.${verdict}`) }}
      </p>
      <AppButton
        class="shrink-0"
        :disabled="!store.canCheck"
        :loading="params.busy"
        data-testid="tune-read"
        @click="store.check()"
      >
        <template #icon><RefreshCw class="size-4" aria-hidden="true" /></template>
        {{ t('quicktune.compare.read') }}
      </AppButton>
    </div>
  </SettingsCard>
</template>
