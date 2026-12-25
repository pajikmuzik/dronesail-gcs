<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChartLine } from '@lucide/vue'
import { AppButton, StateView } from '@/ui'
import { useLogViewStore } from '@/stores/logView'
import { useSettingsStore } from '@/stores/settings'
import LogChart from './LogChart.vue'
import { valueAt } from './logData'
import { logTime } from './logText'
import { useLogSamples } from './useLogSamples'

/** The plots, one per unit, over the same part of the log. */
const { t } = useI18n()
const view = useLogViewStore()
const settings = useSettingsStore()

const box = ref<HTMLElement | null>(null)
const width = ref(0)
let observer: ResizeObserver | null = null
onMounted(() => {
  const el = box.value
  if (!el) return
  width.value = el.clientWidth
  observer = new ResizeObserver(() => (width.value = el.clientWidth))
  observer.observe(el)
})
onBeforeUnmount(() => observer?.disconnect())

const hover = ref<number | null>(null)
/** The time whose values are shown. */
const probe = computed(() => hover.value ?? view.time)
const { samples, exact, error, retry } = useLogSamples(width, probe)

const charts = computed(() =>
  view.plots.map((plot) => ({
    ...plot,
    // Another theme or another set of fields makes a new chart.
    key: [settings.effectiveTheme, plot.id, ...plot.fields.map((f) => f.key)].join('|'),
    series: plot.fields.map((f) => samples.value.byKey.get(f.key)),
  })),
)
</script>

<template>
  <div ref="box" class="flex min-h-0 min-w-0 flex-1 flex-col">
    <StateView
      v-if="charts.length === 0"
      class="flex-1"
      :title="t('logs.view.noPlotsTitle')"
      :description="t('logs.view.noPlots')"
    >
      <template #icon><ChartLine class="size-5 text-fg-subtle" aria-hidden="true" /></template>
    </StateView>
    <StateView
      v-else-if="error !== null"
      class="flex-1"
      kind="error"
      :title="t('logs.view.failedTitle')"
      :description="error"
      data-testid="log-plots-error"
    >
      <AppButton @click="retry">{{ t('logs.view.tryAgain') }}</AppButton>
    </StateView>
    <template v-else>
      <p class="tabular m-0 shrink-0 pr-3 text-right text-caption text-fg-muted" data-testid="log-probe-time">
        {{ t('logs.view.at', { time: logTime(probe, 2) }) }}
      </p>
      <div class="flex min-h-0 flex-1 flex-col scroll-y">
        <LogChart
          v-for="chart in charts"
          :key="chart.key"
          :fields="chart.fields"
          :series="chart.series"
          :values="chart.fields.map((f) => valueAt(exact.get(f.key), probe))"
          :span="samples.span"
          :view="view.view"
          :time="view.time"
          :hover="hover"
          @seek="view.seek"
          @zoom="view.show"
          @hover="hover = $event"
          @remove="view.remove"
        />
      </div>
    </template>
  </div>
</template>
