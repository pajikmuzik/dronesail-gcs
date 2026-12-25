<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleCheck, TriangleAlert } from '@lucide/vue'
import { AppButton, NumberField, SelectField, useToastStore } from '@/ui'
import { useParamsStore } from '@/stores/params'
import ReviewRows from '../shared/ReviewRows.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import { useReviewedWrites } from '../shared/useReviewedWrites'
import {
  CHEMISTRIES,
  MAX_CELLS,
  MAX_PROP_IN,
  MIN_CELLS,
  MIN_PROP_IN,
  PUBLISHED_PROP_IN,
  TUNE_GROUPS,
  initialTune,
  isEstimate,
  readInput,
  reviewTune,
  tunedGains,
  type Chemistry,
  type TuneReview,
} from './initialTune'

/**
 * Starting values for an untuned multicopter (ADR 0013): the pilot gives the
 * propeller and the battery, sees every value as old and new, and writes the
 * ticked ones, one parameter at a time. Disarmed only. The battery failsafe
 * and arming voltages start unticked (maintainer decision).
 */
const { t } = useI18n()
const toasts = useToastStore()
const params = useParamsStore()

const prop = ref<number | null>(null)
const cells = ref<number | null>(null)
const chemistry = ref<Chemistry | undefined>(undefined)
const chemistries = computed(() => CHEMISTRIES.map((c) => ({ value: c, label: t(`fc.tune.initial.${c}`) })))
const input = computed(() => readInput(prop.value, cells.value, chemistry.value))

// ---- review --------------------------------------------------------------------

const list = computed(() => params.current?.params ?? [])
const live = computed<TuneReview>(() =>
  input.value ? reviewTune(initialTune(input.value), list.value) : { rows: [], same: 0, missing: [] },
)
const {
  phase: step,
  review,
  ticked,
  tick,
  chosen,
  failed,
  progress,
  total,
  blocked: reason,
  open,
  close,
  write: writeTicked,
} = useReviewedWrites(live, {
  startsTicked: (row) => row.group !== 'battery',
  onOutdated: () => toasts.push({ tone: 'warn', title: t('fc.tune.initial.outdated') }),
})
const phase = computed(() => (step.value === 'closed' ? 'input' : step.value))
/** Why nothing can be calculated or written now; shown, never only a grey button. */
const blocked = computed(() => (reason.value ? t(`fc.tune.initial.${reason.value}`) : null))
const groups = computed(() =>
  TUNE_GROUPS.map((id) => ({ id, rows: review.value.rows.filter((r) => r.group === id) })).filter(
    (g) => g.rows.length > 0,
  ),
)

/** As it was when the review opened: writing filters does not make a drone "tuned". */
const tuned = computed(() => tunedGains(list.value))

const card = ref<{ $el: HTMLElement } | null>(null)
/** Reads the new step to screen readers and keeps the keyboard in the card. */
async function focusStep() {
  await nextTick()
  card.value?.$el.querySelector<HTMLElement>('[data-step]')?.focus({ preventScroll: true })
}

function calculate() {
  if (input.value && open()) void focusStep()
}
function back() {
  close()
  void focusStep()
}
async function write() {
  const result = await writeTicked()
  if (!result) return
  if (result.failed) {
    toasts.push({
      tone: 'bad',
      title: t('fc.tune.initial.partial', result),
      description: t('fc.tune.initial.partialHint', { name: result.failed }),
    })
  } else {
    toasts.push({ tone: 'ok', title: t('fc.tune.initial.written', { count: result.total }) })
  }
  void focusStep()
}

/** After the first hover (Mission Planner); 4.7 made these gains ten times smaller. */
const hoverGains = computed(() =>
  list.value.some((p) => p.name === 'PSC_D_ACC_P')
    ? { p: 'PSC_D_ACC_P', pFactor: '0.1', i: 'PSC_D_ACC_I', iFactor: '0.2' }
    : { p: 'PSC_ACCZ_P', pFactor: '1', i: 'PSC_ACCZ_I', iFactor: '2' },
)
</script>

<template>
  <SettingsCard
    ref="card"
    :title="t('fc.tune.initial.title')"
    :description="t('fc.tune.initial.hint')"
    data-testid="initial-tune"
  >
    <form
      v-if="phase === 'input'"
      class="grid items-start gap-x-5 gap-y-4 md:grid-cols-3"
      data-testid="initial-tune-input"
      @submit.prevent="calculate"
    >
      <NumberField
        v-model="prop"
        :label="t('fc.tune.initial.prop')"
        :hint="t('fc.tune.initial.propHint', { min: MIN_PROP_IN, max: MAX_PROP_IN })"
        :min="MIN_PROP_IN"
        :max="MAX_PROP_IN"
        :step="0.1"
        :unit="t('fc.tune.initial.inch')"
        data-testid="initial-tune-prop"
      />
      <NumberField
        v-model="cells"
        :label="t('fc.tune.initial.cells')"
        :hint="t('fc.tune.initial.cellsHint', { min: MIN_CELLS, max: MAX_CELLS })"
        :min="MIN_CELLS"
        :max="MAX_CELLS"
        data-testid="initial-tune-cells"
      />
      <SelectField
        v-model="chemistry"
        :label="t('fc.tune.initial.chemistry')"
        :options="chemistries"
        :placeholder="t('fc.tune.initial.chemistryPick')"
        data-testid="initial-tune-chemistry"
      />
      <div class="flex items-center justify-end gap-3 md:col-span-3">
        <p
          class="m-0 mr-auto text-body-sm font-medium text-warn"
          role="status"
          data-testid="initial-tune-blocked"
        >
          {{ blocked ?? '' }}
        </p>
        <AppButton
          type="submit"
          variant="primary"
          :disabled="!input || blocked !== null"
          data-step
          data-testid="initial-tune-calculate"
        >
          {{ t('fc.tune.initial.calculate') }}
        </AppButton>
      </div>
    </form>

    <!-- Review: every change, nothing written yet. -->
    <div
      v-else-if="phase === 'review' && input"
      class="flex flex-col gap-4"
      data-testid="initial-tune-review"
    >
      <div class="flex flex-col gap-0.5 outline-none" tabindex="-1" data-step role="status">
        <p class="m-0 text-body font-semibold">
          {{
            t('fc.tune.initial.for', {
              prop: input.prop_in,
              cells: input.cells,
              chemistry: t(`fc.tune.initial.${input.chemistry}`),
            })
          }}
        </p>
        <p class="m-0 text-body-sm text-fg-muted">
          {{ review.rows.length > 0 ? t('fc.tune.initial.review') : t('fc.tune.initial.nothing') }}
        </p>
      </div>
      <WarningNote
        v-if="tuned.length > 0"
        :title="t('fc.tune.initial.tunedTitle')"
        data-testid="initial-tune-tuned"
      >
        {{ t('fc.tune.initial.tuned', { list: tuned.join(', ') }) }}
      </WarningNote>
      <p
        v-if="isEstimate(input)"
        class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm"
        data-testid="initial-tune-estimate"
      >
        {{ t('fc.tune.initial.estimate', PUBLISHED_PROP_IN) }}
      </p>

      <section v-for="g in groups" :key="g.id" :data-testid="`initial-tune-${g.id}`">
        <h3 class="m-0 text-body-sm font-semibold">{{ t(`fc.tune.initial.group.${g.id}`) }}</h3>
        <p v-if="g.id === 'battery'" class="m-0 text-caption text-fg-muted">
          {{ t('fc.tune.initial.batteryHint') }}
        </p>
        <ReviewRows
          :rows="g.rows"
          :ticked="ticked"
          :disabled="progress !== null"
          testid="initial-tune"
          @tick="tick"
        />
      </section>

      <p v-if="review.same > 0 || review.missing.length > 0" class="m-0 text-caption text-fg-muted">
        <span v-if="review.same > 0">{{ t('fc.tune.initial.same', { count: review.same }) }} </span>
        <span v-if="review.missing.length > 0" data-testid="initial-tune-missing">{{
          t('fc.tune.initial.missing', { list: review.missing.join(', ') })
        }}</span>
      </p>
      <p
        v-if="failed && progress === null"
        class="m-0 flex items-start gap-2 rounded-md bg-bad-soft px-3 py-2 text-body-sm font-medium text-bad"
        role="alert"
        data-testid="initial-tune-failed"
      >
        <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        {{ t('fc.tune.initial.failed') }}
      </p>

      <div class="flex items-center justify-end gap-2">
        <span class="mr-auto text-caption text-fg-muted" role="status">{{
          progress !== null ? t('fc.tune.initial.writing', { done: progress, total }) : (blocked ?? '')
        }}</span>
        <AppButton :disabled="progress !== null" data-testid="initial-tune-back" @click="back">
          {{ t('fc.tune.initial.back') }}
        </AppButton>
        <AppButton
          v-if="review.rows.length > 0"
          variant="primary"
          :disabled="chosen.length === 0 || progress !== null || blocked !== null"
          :loading="progress !== null"
          data-testid="initial-tune-write"
          @click="write"
        >
          {{ t('fc.tune.initial.write', { count: chosen.length }) }}
        </AppButton>
      </div>
    </div>

    <div v-else class="flex flex-col gap-3" data-testid="initial-tune-written">
      <p
        class="m-0 flex items-center gap-2 text-body font-semibold text-ok outline-none"
        tabindex="-1"
        data-step
        role="status"
      >
        <CircleCheck class="size-5 shrink-0" aria-hidden="true" />
        {{ t('fc.tune.initial.written', { count: total }) }}
      </p>
      <h3 class="m-0 text-body-sm font-semibold">{{ t('fc.tune.initial.nextTitle') }}</h3>
      <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-5 text-body-sm">
        <li>{{ t('fc.tune.initial.next1') }}</li>
        <li>{{ t('fc.tune.initial.next2') }}</li>
        <li>{{ t('fc.tune.initial.next3') }}</li>
        <li data-testid="initial-tune-hover">{{ t('fc.tune.initial.next4', hoverGains) }}</li>
      </ol>
      <div class="flex justify-end">
        <AppButton data-testid="initial-tune-close" @click="back">{{ t('fc.tune.initial.close') }}</AppButton>
      </div>
    </div>
  </SettingsCard>
</template>
