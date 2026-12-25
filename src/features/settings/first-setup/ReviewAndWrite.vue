<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleCheck, TriangleAlert } from '@lucide/vue'
import { AppButton, useToastStore } from '@/ui'
import { useParamsStore } from '@/stores/params'
import { reviewValues, type WantedValue } from '../shared/reviewValues'
import ReviewRows from '../shared/ReviewRows.vue'
import { useReviewedWrites } from '../shared/useReviewedWrites'

/**
 * Review and one Write for the values a step proposes (ADR 0029). The
 * default slot is the choice they come from; it is hidden while the pilot
 * reviews, so nothing can change what the review shows.
 */
const props = defineProps<{
  /** `null` until the choice is complete. */
  wanted: readonly WantedValue[] | null
  testid: string
  /** Offered, not proposed: these start unticked. */
  optional?: readonly string[]
  /** Said about values the vehicle does not have, in place of "Not on this vehicle". */
  missingText?: (names: string) => string
}>()
const { t } = useI18n()
const toasts = useToastStore()
const params = useParamsStore()

const live = computed(() => reviewValues(props.wanted ?? [], params.current?.params ?? []))
const { phase, review, ticked, tick, chosen, failed, progress, total, blocked, open, close, write } =
  useReviewedWrites(live, {
    startsTicked: (row) => !props.optional?.includes(row.name),
    onOutdated: () => toasts.push({ tone: 'warn', title: t('firstSetup.review.outdated') }),
  })
const reason = computed(() => (blocked.value ? t(`firstSetup.review.${blocked.value}`) : ''))
const missing = computed(() => {
  const names = review.value.missing.join(', ')
  if (!names) return null
  return props.missingText?.(names) ?? t('firstSetup.review.missing', { list: names })
})
const nothing = computed(() => props.wanted !== null && live.value.rows.length === 0)
// Another choice after a write starts over.
watch(
  () => JSON.stringify(props.wanted),
  () => {
    if (phase.value === 'written') close()
  },
)

const root = ref<HTMLElement | null>(null)
async function focusStep() {
  await nextTick()
  root.value?.querySelector<HTMLElement>('[data-step]')?.focus({ preventScroll: true })
}
function start() {
  if (props.wanted && open()) void focusStep()
}
function back() {
  close()
  void focusStep()
}
async function send() {
  const result = await write()
  if (!result) return
  toasts.push(
    result.failed
      ? {
          tone: 'bad',
          title: t('firstSetup.review.partial', { done: result.done, total: result.total }),
          description: t('firstSetup.review.partialHint', { name: result.failed }),
        }
      : { tone: 'ok', title: t('firstSetup.review.written', { count: result.total }) },
  )
  void focusStep()
}
</script>

<template>
  <div ref="root" class="flex flex-col gap-4" :data-testid="testid">
    <template v-if="phase === 'closed'">
      <slot />
      <div class="flex items-center justify-end gap-3">
        <p class="m-0 mr-auto text-body-sm text-fg-muted" role="status" :data-testid="`${testid}-status`">
          {{ reason || (nothing ? (missing ?? t('firstSetup.review.nothing')) : '') }}
        </p>
        <AppButton
          variant="primary"
          :disabled="!wanted || nothing || blocked !== null"
          data-step
          :data-testid="`${testid}-open`"
          @click="start"
        >
          {{ t('firstSetup.review.open') }}
        </AppButton>
      </div>
    </template>

    <template v-else-if="phase === 'review'">
      <p class="m-0 text-body-sm outline-none" tabindex="-1" data-step role="status">
        {{ review.rows.length > 0 ? t('firstSetup.review.intro') : t('firstSetup.review.nothing') }}
      </p>
      <div>
        <ReviewRows
          :rows="review.rows"
          :ticked="ticked"
          :disabled="progress !== null"
          :testid="testid"
          @tick="tick"
        />
      </div>
      <p v-if="review.same > 0 || missing" class="m-0 flex flex-wrap gap-x-2 text-caption text-fg-muted">
        <span v-if="review.same > 0">{{ t('firstSetup.review.same', { count: review.same }) }}</span>
        <span v-if="missing">{{ missing }}</span>
      </p>
      <p
        v-if="failed && progress === null"
        class="m-0 flex items-start gap-2 rounded-md bg-bad-soft px-3 py-2 text-body-sm font-medium text-bad"
        role="alert"
        :data-testid="`${testid}-failed`"
      >
        <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        {{ t('firstSetup.review.failed') }}
      </p>
      <div class="flex items-center justify-end gap-2">
        <span class="mr-auto text-caption text-fg-muted" role="status">{{
          progress !== null ? t('firstSetup.review.writing', { done: progress, total }) : reason
        }}</span>
        <AppButton :disabled="progress !== null" :data-testid="`${testid}-back`" @click="back">
          {{ t('firstSetup.review.back') }}
        </AppButton>
        <AppButton
          v-if="review.rows.length > 0"
          variant="primary"
          :disabled="chosen.length === 0 || progress !== null || blocked !== null"
          :loading="progress !== null"
          :data-testid="`${testid}-write`"
          @click="send"
        >
          {{ t('firstSetup.review.write', { count: chosen.length }) }}
        </AppButton>
      </div>
    </template>

    <template v-else>
      <p
        class="m-0 flex items-center gap-2 text-body font-semibold text-ok outline-none"
        tabindex="-1"
        data-step
        role="status"
        :data-testid="`${testid}-written`"
      >
        <CircleCheck class="size-5 shrink-0" aria-hidden="true" />
        {{ t('firstSetup.review.written', { count: total }) }}
      </p>
      <p v-if="params.pendingReboot.length > 0" class="m-0 text-body-sm">
        {{ t('firstSetup.review.reboot') }}
      </p>
      <p v-if="missing" class="m-0 text-body-sm">{{ missing }}</p>
      <div class="flex justify-end">
        <AppButton :data-testid="`${testid}-close`" @click="back">{{
          t('firstSetup.review.close')
        }}</AppButton>
      </div>
    </template>
  </div>
</template>
