<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { StateView } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import SettingsCard from '../shared/SettingsCard.vue'
import { listedOptions } from '../parameters/paramView'
import { RC_LIMIT_MAX_US, RC_LIMIT_MIN_US } from '../setup/setupStatus'
import { useSetupVehicle } from '../setup/useSetupVehicle'

/**
 * Servo outputs 1–16 as the autopilot drives them (`SERVO_OUTPUT_RAW`, asked
 * for while the Motors page is open), each with its function
 * (`SERVOn_FUNCTION`) and its range (`SERVOn_MIN`/`MAX`, trim tick). A row
 * picks the output whose settings the page shows. Read only.
 */
const selected = defineModel<number>('selected', { required: true })
const { t } = useI18n()
const metaStore = useParamMetaStore()
const { telemetry, isStale, param, lowBandwidth } = useSetupVehicle()

/** `SERVO_OUTPUT_RAW` is requested every 200 ms (1 s on a low-bandwidth link; see `output_rates`). */
const periodMs = computed(() => (lowBandwidth.value ? 1000 : 200))
const OUTPUTS = Array.from({ length: 16 }, (_, i) => i + 1)
const SPAN_US = RC_LIMIT_MAX_US - RC_LIMIT_MIN_US
const pct = (us: number) => Math.min(100, Math.max(0, ((us - RC_LIMIT_MIN_US) / SPAN_US) * 100))

const servo = computed(() => telemetry.value?.servo ?? null)
const stale = computed(() => isStale(servo.value?.age_ms, periodMs.value))

function functionLabel(n: number): string {
  const name = `SERVO${n}_FUNCTION`
  const value = param(name)
  if (value === null) return '—'
  return listedOptions(metaStore.of(name)).find((o) => o.value === value)?.label ?? String(value)
}

const rows = computed(() =>
  OUTPUTS.map((n) => {
    const us = servo.value?.outputs_us[n - 1] ?? null
    const min = param(`SERVO${n}_MIN`)
    const max = param(`SERVO${n}_MAX`)
    const trim = param(`SERVO${n}_TRIM`)
    return {
      n,
      us,
      text: us === null ? '—' : `${us} ${t('units.us')}`,
      fill: us === null ? null : pct(us),
      fn: functionLabel(n),
      unused: param(`SERVO${n}_FUNCTION`) === 0,
      reversed: param(`SERVO${n}_REVERSED`) === 1,
      range:
        min !== null && max !== null && max > min ? { left: pct(min), width: pct(max) - pct(min) } : null,
      trim: trim === null ? null : pct(trim),
    }
  }),
)

const card = ref<{ $el: HTMLElement } | null>(null)
const STEP: Record<string, number> = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }
function onKey(event: KeyboardEvent, index: number) {
  const n = OUTPUTS.length
  const step = STEP[event.key] ?? 0
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? n - 1 : step ? (index + step + n) % n : null
  if (next === null) return
  event.preventDefault()
  selected.value = next + 1
  card.value?.$el.querySelector<HTMLElement>(`[data-output="${next + 1}"]`)?.focus()
}
</script>

<template>
  <SettingsCard
    ref="card"
    :title="t('fc.motors.outputs.title')"
    :description="t('fc.motors.outputs.description')"
    data-testid="outputs"
  >
    <StateView v-if="!servo" compact kind="loading" :title="t('setup.waiting')" />
    <template v-else>
      <div
        role="radiogroup"
        :aria-label="t('fc.motors.outputs.pick')"
        class="flex flex-1 flex-col"
        :class="stale ? 'opacity-60' : ''"
        data-testid="output-rows"
      >
        <button
          v-for="(row, i) in rows"
          :key="row.n"
          type="button"
          role="radio"
          :aria-checked="row.n === selected"
          :tabindex="row.n === selected ? 0 : -1"
          class="grid min-h-hit flex-1 grid-cols-[10rem_minmax(0,1fr)_4.5rem] items-center gap-3 rounded-sm border-b border-line px-2 text-left last:border-0 hover:bg-surface-2"
          :class="row.n === selected ? 'bg-accent-soft hover:bg-accent-soft' : ''"
          :data-output="row.n"
          @click="selected = row.n"
          @keydown="onKey($event, i)"
        >
          <span class="flex min-w-0 flex-col leading-tight">
            <span class="text-body-sm font-medium">{{ t('fc.motors.outputs.output', { n: row.n }) }}</span>
            <span
              class="truncate text-caption"
              :class="row.unused ? 'text-fg-subtle' : 'text-fg-muted'"
              data-testid="output-function"
              >{{ [row.fn, row.reversed ? t('fc.rc.reversed') : ''].filter(Boolean).join(', ') }}</span
            >
          </span>
          <span
            class="relative h-3 overflow-hidden rounded-pill bg-surface shadow-[inset_0_0_0_1px_var(--line)]"
            aria-hidden="true"
          >
            <span
              v-if="row.range"
              class="absolute inset-y-0 bg-accent-soft"
              :style="{ left: `${row.range.left}%`, width: `${row.range.width}%` }"
              aria-hidden="true"
            />
            <span
              v-if="row.fill !== null"
              class="absolute inset-y-0 left-0 rounded-pill bg-accent"
              :style="{ width: `${row.fill}%` }"
              aria-hidden="true"
            />
            <span
              v-if="row.trim !== null"
              class="absolute inset-y-0 w-0.5 -translate-x-1/2 bg-fg"
              :style="{ left: `${row.trim}%` }"
              aria-hidden="true"
            />
          </span>
          <span class="text-right text-body-sm font-medium tabular-nums" data-testid="output-value">{{
            row.text
          }}</span>
        </button>
      </div>
      <p
        class="m-0 text-caption"
        :class="stale ? 'font-medium text-warn' : 'text-fg-muted'"
        data-testid="outputs-note"
      >
        {{ stale ? t('setup.stale') : t('fc.motors.outputs.legend') }}
      </p>
    </template>
  </SettingsCard>
</template>
