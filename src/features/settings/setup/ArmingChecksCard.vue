<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton } from '@/ui'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useArmingReportStore } from '@/stores/armingReport'
import { useMessagesStore } from '@/stores/messages'
import { useParamsStore } from '@/stores/params'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import { useParamValue } from '../shared/useParamValue'
import { ARMING_CHECKS, RUN_PARAM, SKIP_PARAM, allChecks, skippedChecks, valueSkipping } from './armingChecks'
import { checkResults, type CheckKey, type CheckState } from './armingResults'
import { latestPrearmReport } from './setupStatus'

/**
 * Which checks the vehicle runs before it arms. Ticks only make a draft; the
 * parameter row below writes it, with Write (Hold when armed), so turning a
 * check off is always a second, deliberate step. The dots show how each check
 * went on the vehicle, so they follow its setting, not the draft.
 */
const { t } = useI18n()
const params = useParamsStore()
const metaStore = useParamMetaStore()
const messages = useMessagesStore()
const armingReport = useArmingReportStore()

const name = computed(() =>
  params.current?.params.some((p) => p.name === SKIP_PARAM) ? SKIP_PARAM : RUN_PARAM,
)
const setting = useParamValue(name)
const known = computed(() => setting.shown.value !== null)

const skippedBy = (value: number | null) =>
  value === null ? new Set<number>() : skippedChecks(name.value, value)
const skipped = computed(() => skippedBy(setting.shown.value))
const skippedNow = computed(() => skippedBy(setting.current.value))

/**
 * The checks the firmware documents for this vehicle (a copter has no
 * airspeed check), and any other one that is off now, so none is off unseen.
 */
const checks = computed(() => {
  const documented = metaStore.of(name.value)?.bits ?? []
  if (documented.length === 0) return ARMING_CHECKS
  const bits = new Set(documented.map((b) => b.bit))
  return ARMING_CHECKS.filter((c) => bits.has(c.bit) || skippedNow.value.has(c.bit))
})
const locked = computed(
  () => !params.vehicle || params.vehicle.stale || params.busy || params.writeLock || params.writing !== null,
)

function pick(off: Set<number>) {
  // With every listed check off, the unlisted ones go too: "all off" is one state.
  const all = checks.value.every((c) => off.has(c.bit))
  setting.pick(valueSkipping(name.value, all ? allChecks() : off))
}
function toggle(bit: number, on: boolean) {
  const off = new Set(skipped.value)
  if (on) off.delete(bit)
  else off.add(bit)
  pick(off)
}

/** A result older than this is not the vehicle's answer of now (`SYS_STATUS` comes at least every few seconds). */
const HEALTH_VALID_MS = 10_000
const results = computed(() => {
  const v = params.vehicle
  const health = v?.telemetry.health
  const nowUnixMs = Date.now()
  const age = health?.age_ms ?? Infinity
  const heard = !!v && !v.stale && !v.armed && age <= HEALTH_VALID_MS
  return checkResults({
    prearm: heard ? (health?.prearm ?? null) : null,
    prearmAtUnixMs: nowUnixMs - age,
    report: v ? latestPrearmReport(messages.list, v.system_id) : null,
    off: skippedNow.value,
    notBeforeUnixMs: armingReport.notBeforeUnixMs,
    nowUnixMs,
  })
})
const DOT: Record<CheckState, string> = {
  pass: 'bg-ok',
  fail: 'bg-bad',
  off: 'bg-fg-subtle',
  unknown: 'bg-fg-subtle',
}
const stateOf = (key: CheckKey) => results.value.get(key)?.state ?? 'unknown'
/** The vehicle's own words for a failure. */
const reasonOf = (key: CheckKey) => results.value.get(key)?.reason

/** What the value in the row below means, in words. */
function explain(value: number): string {
  const off = skippedChecks(name.value, value)
  if (off.size === 0) return t('setup.arming.effect.all')
  if (off.size === ARMING_CHECKS.length) return t('setup.arming.effect.none')
  const only = off.size === 1 ? ARMING_CHECKS.find((c) => off.has(c.bit)) : undefined
  // One line, so the row keeps its height: the ticks above say which ones.
  return only
    ? t('setup.arming.effect.one', { name: t(`setup.arming.checks.${only.key}.name`) })
    : t('setup.arming.effect.some', { count: off.size })
}
</script>

<template>
  <!-- Without a vehicle the card above already says so. -->
  <ParamsReady v-if="params.vehicle">
    <SettingsCard
      :title="t('setup.arming.title')"
      :description="t('setup.arming.description')"
      data-testid="arming-checks"
    >
      <template v-if="known" #actions>
        <AppButton
          :disabled="locked || skipped.size === 0"
          data-testid="arming-all-on"
          @click="pick(new Set())"
        >
          {{ t('setup.arming.allOn') }}
        </AppButton>
        <AppButton
          :disabled="locked || skipped.size === ARMING_CHECKS.length"
          data-testid="arming-all-off"
          @click="pick(allChecks())"
        >
          {{ t('setup.arming.allOff') }}
        </AppButton>
      </template>

      <template v-if="known">
        <div
          class="grid gap-x-6 sm:grid-cols-2 xl:grid-cols-3"
          role="group"
          :aria-label="t('setup.arming.title')"
        >
          <label
            v-for="c in checks"
            :key="c.key"
            class="flex min-h-16 cursor-pointer items-center gap-3 border-b border-line py-1.5 text-body-sm"
            :data-testid="`arming-check-${c.key}`"
          >
            <input
              type="checkbox"
              class="size-5 shrink-0 cursor-pointer accent-[var(--accent)]"
              :checked="!skipped.has(c.bit)"
              :disabled="locked"
              @change="toggle(c.bit, ($event.target as HTMLInputElement).checked)"
            />
            <span class="flex min-w-0 flex-col leading-tight">
              <span class="font-medium" :class="skipped.has(c.bit) && 'text-warn'">{{
                t(`setup.arming.checks.${c.key}.name`)
              }}</span>
              <span
                class="text-caption [overflow-wrap:anywhere]"
                :class="reasonOf(c.key) ? 'text-bad' : 'text-fg-muted'"
                >{{ reasonOf(c.key) ?? t(`setup.arming.checks.${c.key}.hint`) }}</span
              >
            </span>
            <span
              class="mr-1 ml-auto size-2.5 shrink-0 rounded-full"
              :class="DOT[stateOf(c.key)]"
              role="img"
              :aria-label="t(`setup.arming.result.${stateOf(c.key)}`)"
              :title="t(`setup.arming.result.${stateOf(c.key)}`)"
              :data-state="stateOf(c.key)"
              :data-testid="`arming-result-${c.key}`"
            />
          </label>
        </div>
        <p class="m-0 text-caption text-fg-muted">{{ t('setup.arming.legend') }}</p>
        <ParamField :name="name" :explain="explain" :explain-tone="skipped.size > 0 ? 'warn' : 'muted'" />
        <p class="m-0 text-caption text-fg-muted">{{ t('setup.arming.always') }}</p>
      </template>
      <p v-else class="m-0 text-body-sm text-fg-muted" data-testid="arming-unknown">
        {{ t('setup.arming.unknown') }}
      </p>
    </SettingsCard>
  </ParamsReady>
</template>
