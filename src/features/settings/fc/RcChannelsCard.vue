<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRight } from '@lucide/vue'
import { AppButton, StateView, useToastStore } from '@/ui'
import { useParamsStore } from '@/stores/params'
import SettingsCard from '../shared/SettingsCard.vue'
import { RC_LIMIT_MAX_US, RC_LIMIT_MIN_US, channelRoles } from '../setup/setupStatus'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import {
  RC_PERIOD_MS,
  addSample,
  finishCapture,
  idle,
  moved,
  startCapture,
  validPulse,
  writeAll,
  type CalibrationState,
  type Range,
} from './rcCalibration'

/**
 * Live RC input (`RC_CHANNELS`) with the calibrated range and trim of each
 * channel; a row picks the channel whose settings the page shows. RC
 * calibration (disarmed only) records the range the pilot moves each channel
 * through, then shows every change; nothing is written until the pilot
 * presses Write, and then one parameter at a time through the store.
 */
const selected = defineModel<number>('selected', { required: true })
const { t } = useI18n()
const toasts = useToastStore()
const params = useParamsStore()
const lockKey = Symbol('RC calibration')
const { vehicle, telemetry, isStale, param } = useSetupVehicle()

const SPAN_US = RC_LIMIT_MAX_US - RC_LIMIT_MIN_US

const rc = computed(() => telemetry.value?.rc ?? null)
const stale = computed(() => isStale(rc.value?.age_ms, RC_PERIOD_MS))
/** Repeated by the vehicle, perhaps from before the radio was lost. */
const maybeOld = computed(() => rc.value?.maybe_old ?? false)
const roles = computed(() => channelRoles(param, vehicle.value?.class))
const pct = (us: number) => Math.min(100, Math.max(0, ((us - RC_LIMIT_MIN_US) / SPAN_US) * 100))

// ---- calibration ------------------------------------------------------------

const cal = ref<CalibrationState>(idle())
const progress = ref<number | null>(null)
const armed = computed(() => vehicle.value?.armed ?? false)
/** Calibration needs a live, disarmed vehicle and fresh RC input. */
const canCalibrate = computed(
  () => !!vehicle.value && !vehicle.value.stale && !armed.value && !!rc.value && !stale.value,
)

watch(
  () => rc.value?.channels_us,
  (us) => {
    if (us) cal.value = addSample(cal.value, us)
  },
)
// Arming, losing the vehicle or switching to another ends a calibration unwritten.
watch(
  [armed, () => vehicle.value?.system_id, () => vehicle.value?.stale],
  ([isArmed, systemId, lost], [, before]) => {
    if (cal.value.phase === 'idle' || progress.value !== null) return
    if (isArmed || lost || systemId === undefined || systemId !== before) cal.value = idle()
  },
)

const old = (n: number): Range => ({
  min_us: param(`RC${n}_MIN`),
  trim_us: param(`RC${n}_TRIM`),
  max_us: param(`RC${n}_MAX`),
})
/** Roll, pitch and yaw: meant to be centred when the pilot presses Finish. */
const sticks = computed(
  () =>
    new Set(
      [...roles.value].filter(([, r]) => r.some((x) => x !== 'throttle' && x !== 'mode')).map(([n]) => n),
    ),
)
/** Why Calibrate is off, shown next to it (never only on hover). */
const blocked = computed(() => {
  if (canCalibrate.value || !vehicle.value) return null
  return armed.value ? t('fc.rc.cal.armed') : t('fc.rc.cal.needsInput')
})

// While a calibration is open, parameter fields stay read-only: nothing writes
// between its writes, and what the review shows cannot change underneath it.
watch(
  () => cal.value.phase !== 'idle',
  (open) => params.setWriteLock(lockKey, open),
  { immediate: true },
)
onBeforeUnmount(() => {
  if (cal.value.phase !== 'idle') params.setWriteLock(lockKey, false)
})

const card = ref<{ $el: HTMLElement } | null>(null)
/** Keeps keyboard focus in the card when its buttons change. */
async function focusIn(testid: string) {
  await nextTick()
  card.value?.$el.querySelector<HTMLElement>(`[data-testid="${testid}"]`)?.focus()
}
const start = () => {
  if (!canCalibrate.value) return
  cal.value = startCapture()
  void focusIn('rc-cal-finish')
}
const finish = () => {
  if (!rc.value || stale.value) return
  cal.value = finishCapture(cal.value, old, sticks.value)
  void focusIn(proposal.value?.writes.length ? 'rc-cal-write' : 'rc-cal-discard')
}
const discard = () => {
  cal.value = idle()
  void focusIn('rc-cal-start')
}
const proposal = computed(() => (cal.value.phase === 'review' ? cal.value.proposal : null))

async function writeProposal() {
  const p = proposal.value
  const systemId = vehicle.value?.system_id
  if (!p || systemId === undefined || armed.value || progress.value !== null) return
  progress.value = 0
  const result = await writeAll(
    p.writes,
    // Re-checked before every write: arming or losing the vehicle stops the rest.
    (name, value) =>
      armed.value || !vehicle.value || vehicle.value.stale
        ? Promise.resolve({ kind: 'cancelled' } as const)
        : params.write(name, value, { quiet: true, systemId }),
    (done) => (progress.value = done),
  )
  progress.value = null
  cal.value = idle()
  void focusIn('rc-cal-start')
  if (result.failed) {
    toasts.push({
      tone: 'bad',
      title: t('fc.rc.cal.partial', { done: result.done, total: p.writes.length }),
      description: t('fc.rc.cal.partialHint', { name: result.failed.name }),
    })
  } else {
    toasts.push({ tone: 'ok', title: t('fc.rc.cal.written', { count: p.writes.length }) })
  }
}

// ---- rows ------------------------------------------------------------------

const seen = computed(() => (cal.value.phase === 'capturing' ? cal.value.seen : []))
const channels = computed(() =>
  (rc.value?.channels_us ?? []).map((raw, i) => {
    const n = i + 1
    const range = old(n)
    const us = validPulse(raw) ? raw : null
    const s = seen.value[i]
    return {
      n,
      us,
      fill: us === null ? null : pct(us),
      text: us === null ? '—' : `${us} ${t('units.us')}`,
      roles: (roles.value.get(n) ?? []).map((r) => t(`setup.radio.role.${r}`)).join(', '),
      reversed: param(`RC${n}_REVERSED`) === 1,
      range:
        range.min_us !== null && range.max_us !== null && range.max_us > range.min_us
          ? { left: pct(range.min_us), width: pct(range.max_us) - pct(range.min_us) }
          : null,
      trim: range.trim_us !== null ? pct(range.trim_us) : null,
      seen: s ? { left: pct(s.low_us), width: pct(s.high_us) - pct(s.low_us), done: moved(s) } : null,
    }
  }),
)

const STEP: Record<string, number> = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }
function onKey(event: KeyboardEvent, index: number) {
  const n = channels.value.length
  const step = STEP[event.key] ?? 0
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? n - 1 : step ? (index + step + n) % n : null
  const ch = next === null ? undefined : channels.value[next]
  if (next === null || !ch) return
  event.preventDefault()
  selected.value = ch.n
  card.value?.$el.querySelector<HTMLElement>(`[data-channel="${ch.n}"]`)?.focus()
}
const tabStop = computed(() =>
  channels.value.some((c) => c.n === selected.value) ? selected.value : (channels.value[0]?.n ?? null),
)

const cell = (v: number | null) => (v === null ? '—' : String(v))

/** The line under the bars: stale input first, then why Calibrate is off, else the legend. */
const note = computed(() => {
  if (stale.value) return { text: t('setup.stale'), tone: 'font-medium text-warn', testid: 'rc-stale' }
  if (cal.value.phase === 'idle' && blocked.value)
    return { text: blocked.value, tone: 'font-medium text-warn', testid: 'rc-cal-blocked' }
  if (cal.value.phase === 'idle' && maybeOld.value)
    return { text: t('fc.rc.maybeOldHint'), tone: 'font-medium text-warn', testid: 'rc-maybe-old' }
  const text = cal.value.phase === 'capturing' ? t('fc.rc.cal.legend') : t('setup.radio.legend')
  return { text, tone: 'text-fg-muted', testid: 'rc-legend' }
})
</script>

<template>
  <SettingsCard
    ref="card"
    :title="t('fc.rc.channels')"
    :description="t('fc.rc.channelsHint')"
    data-testid="rc-channels"
  >
    <template #actions>
      <template v-if="cal.phase === 'capturing'">
        <AppButton data-testid="rc-cal-cancel" @click="discard">{{ t('fc.rc.cal.cancel') }}</AppButton>
        <AppButton variant="primary" :disabled="!rc || stale" data-testid="rc-cal-finish" @click="finish">
          {{ t('fc.rc.cal.finish') }}
        </AppButton>
      </template>
      <AppButton
        v-else-if="cal.phase === 'idle'"
        :disabled="!canCalibrate"
        data-testid="rc-cal-start"
        @click="start"
      >
        {{ t('fc.rc.cal.start') }}
      </AppButton>
    </template>

    <p
      v-if="cal.phase === 'capturing'"
      class="m-0 rounded-md bg-accent-soft px-4 py-3 text-body-sm"
      role="status"
      data-testid="rc-cal-steps"
    >
      {{ t('fc.rc.cal.steps') }}
    </p>

    <!-- Review: every change, nothing written yet. -->
    <section v-if="proposal" class="flex flex-col gap-3" data-testid="rc-cal-review">
      <p class="m-0 text-body-sm">
        {{ proposal.writes.length > 0 ? t('fc.rc.cal.review') : t('fc.rc.cal.nothing') }}
      </p>
      <table v-if="proposal.changed.length > 0" class="w-full border-collapse text-body-sm tabular-nums">
        <thead>
          <tr class="text-left text-caption text-fg-muted">
            <th class="py-1 font-medium">{{ t('fc.rc.cal.channel') }}</th>
            <th class="py-1 font-medium">{{ t('fc.rc.cal.min') }}</th>
            <th class="py-1 font-medium">{{ t('fc.rc.cal.trim') }}</th>
            <th class="py-1 font-medium">{{ t('fc.rc.cal.max') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="c in proposal.changed" :key="c.channel" class="border-t border-line">
            <td class="py-1.5">{{ t('setup.radio.channel', { n: c.channel }) }}</td>
            <td v-for="k in ['min_us', 'trim_us', 'max_us'] as const" :key="k" class="py-1.5">
              <span class="inline-flex items-center gap-1">
                <span class="text-fg-muted">{{ cell(c.old[k]) }}</span>
                <ArrowRight class="size-3 text-fg-subtle" aria-hidden="true" />
                <span
                  :class="[
                    c.old[k] !== c.next[k] ? 'font-semibold text-accent' : '',
                    k === 'trim_us' && proposal.offCentre.includes(c.channel) ? 'text-warn!' : '',
                  ]"
                  >{{ cell(c.next[k]) }}</span
                >
              </span>
            </td>
          </tr>
        </tbody>
      </table>
      <p
        v-if="proposal.offCentre.length > 0"
        class="m-0 rounded-md bg-warn-soft px-3 py-2 text-body-sm font-medium text-warn"
        role="alert"
        data-testid="rc-cal-off-centre"
      >
        {{ t('fc.rc.cal.offCentre', { list: proposal.offCentre.join(', ') }) }}
      </p>
      <p v-if="proposal.lost.length > 0" class="m-0 text-caption text-warn">
        {{ t('fc.rc.cal.lost', { list: proposal.lost.join(', ') }) }}
      </p>
      <p v-if="proposal.unmoved.length > 0" class="m-0 text-caption text-fg-muted">
        {{ t('fc.rc.cal.unmoved', { list: proposal.unmoved.join(', ') }) }}
      </p>
      <div class="flex items-center justify-end gap-2">
        <span v-if="progress !== null" class="mr-auto text-caption text-fg-muted" role="status">
          {{ t('fc.rc.cal.writing', { done: progress, total: proposal.writes.length }) }}
        </span>
        <span v-else-if="armed" class="mr-auto text-caption text-warn">{{ t('fc.rc.cal.armed') }}</span>
        <AppButton :disabled="progress !== null" data-testid="rc-cal-discard" @click="discard">
          {{ t('fc.rc.cal.discard') }}
        </AppButton>
        <AppButton
          v-if="proposal.writes.length > 0"
          variant="primary"
          :disabled="armed || progress !== null || !vehicle || vehicle.stale"
          :loading="progress !== null"
          data-testid="rc-cal-write"
          @click="writeProposal"
        >
          {{ t('fc.rc.cal.write', { count: proposal.writes.length }) }}
        </AppButton>
      </div>
    </section>

    <template v-else>
      <StateView v-if="!rc" compact kind="loading" :title="t('setup.waiting')" />
      <StateView
        v-else-if="channels.length === 0"
        :title="t('setup.radio.noInput')"
        :description="t('setup.radio.noInputHint')"
      />
      <div
        v-else
        role="radiogroup"
        :aria-label="t('fc.rc.pick')"
        class="flex flex-1 flex-col"
        :class="stale || maybeOld ? 'opacity-60' : ''"
        data-testid="rc-rows"
      >
        <button
          v-for="(ch, i) in channels"
          :key="ch.n"
          type="button"
          role="radio"
          :aria-checked="ch.n === selected"
          :tabindex="ch.n === tabStop ? 0 : -1"
          class="grid min-h-hit flex-1 grid-cols-[8.5rem_minmax(0,1fr)_4.5rem] items-center gap-3 rounded-sm border-b border-line px-2 text-left last:border-0 hover:bg-surface-2"
          :class="ch.n === selected ? 'bg-accent-soft hover:bg-accent-soft' : ''"
          :data-channel="ch.n"
          @click="selected = ch.n"
          @keydown="onKey($event, i)"
        >
          <span class="flex min-w-0 flex-col leading-tight">
            <span class="text-body-sm font-medium">{{ t('setup.radio.channel', { n: ch.n }) }}</span>
            <span class="truncate text-caption text-fg-muted" data-testid="rc-role">{{
              [ch.roles, ch.reversed ? t('fc.rc.reversed') : ''].filter(Boolean).join(' · ')
            }}</span>
          </span>
          <span
            class="relative h-3 overflow-hidden rounded-pill bg-surface shadow-[inset_0_0_0_1px_var(--line)]"
            role="meter"
            :aria-label="t('setup.radio.channel', { n: ch.n })"
            :aria-valuemin="RC_LIMIT_MIN_US"
            :aria-valuemax="RC_LIMIT_MAX_US"
            :aria-valuenow="ch.us ?? undefined"
            :aria-valuetext="ch.text"
          >
            <span
              v-if="ch.range"
              class="absolute inset-y-0 bg-accent-soft"
              :style="{ left: `${ch.range.left}%`, width: `${ch.range.width}%` }"
              aria-hidden="true"
            />
            <span
              v-if="ch.fill !== null"
              class="absolute inset-y-0 left-0 rounded-pill bg-accent"
              :style="{ width: `${ch.fill}%` }"
              aria-hidden="true"
            />
            <span
              v-if="ch.seen"
              class="absolute inset-y-0 rounded-pill shadow-[inset_0_0_0_2px_var(--fg)]"
              :class="ch.seen.done ? '' : 'opacity-40'"
              :style="{ left: `${ch.seen.left}%`, width: `${ch.seen.width}%` }"
              aria-hidden="true"
              data-testid="rc-seen"
            />
            <span
              v-if="ch.trim !== null"
              class="absolute inset-y-0 w-0.5 -translate-x-1/2 bg-fg"
              :style="{ left: `${ch.trim}%` }"
              aria-hidden="true"
            />
          </span>
          <span class="text-right text-body-sm font-medium tabular-nums" data-testid="rc-value">{{
            ch.text
          }}</span>
        </button>
      </div>
      <!-- Stale input and why Calibrate is off take the legend's line, so the title keeps its width. -->
      <p class="m-0 text-caption" :class="note.tone" :data-testid="note.testid">{{ note.text }}</p>
    </template>
  </SettingsCard>
</template>
