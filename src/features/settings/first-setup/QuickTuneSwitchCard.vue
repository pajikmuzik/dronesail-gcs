<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { SegmentedControl } from '@/ui'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import SettingsCard from '../shared/SettingsCard.vue'
import {
  neverSaves,
  otherFunctions,
  switchEffect,
  switchKind,
  tuneChannels,
  tuneSwitchValues,
  type SwitchKind,
} from './quicktune'
import ReviewAndWrite from './ReviewAndWrite.vue'
import SwitchRow from './SwitchRow.vue'
import type { SwitchPosition } from './switches'
import { useSwitchFinder } from './useSwitchFinder'

/**
 * The switch that starts, puts back and saves a tune. The script goes by the
 * pulse, not by where the switch points, so the position is shown live.
 */
const { t } = useI18n()
const picked = ref<number | null>(null)
const pickedKind = ref<SwitchKind | null>(null)
const { param } = useSetupVehicle()
const { vehicle, live, channels, positionOf, listening, listen } = useSwitchFinder<'tune'>({
  onFound: (_, n) => (picked.value = n),
  taken: () => otherFunctions(param),
})
watch(
  () => vehicle.value?.system_id,
  () => {
    picked.value = null
    pickedKind.value = null
  },
)

const channel = computed(() => picked.value ?? tuneChannels(param)[0] ?? null)
const kind = computed({
  get: () => pickedKind.value ?? switchKind(param),
  set: (k) => (pickedKind.value = k),
})
const KINDS = computed(() =>
  (['three', 'two'] as const).map((value) => ({ value, label: t(`quicktune.switch.${value}`) })),
)
const position = computed(() => positionOf(channel.value))
const POSITIONS: readonly SwitchPosition[] = ['low', 'middle', 'high']
/** With three positions the pilot saves; a time left from a two-position switch does it for them. */
const savesItself = computed(() => switchKind(param) === 'three' && (param('QUIK_AUTO_SAVE') ?? 0) > 0)
const wanted = computed(() =>
  channel.value === null ||
  (picked.value === null && pickedKind.value === null && !neverSaves(param) && !savesItself.value)
    ? null
    : tuneSwitchValues(channel.value, kind.value, param),
)
</script>

<template>
  <SettingsCard
    :title="t('quicktune.switch.title')"
    :description="t('quicktune.switch.description')"
    data-testid="quicktune-switch-card"
  >
    <ReviewAndWrite :wanted="wanted" testid="quicktune-switch">
      <SwitchRow
        :label="t('quicktune.switch.label')"
        :hint="t('quicktune.switch.hint')"
        :channel="channel"
        :channels="channels"
        :position="position"
        :live="live"
        :listening="listening === 'tune'"
        testid="switch-tune"
        @pick="(n) => (picked = n)"
        @listen="listen('tune')"
      />
      <SegmentedControl
        v-model="kind"
        :options="KINDS"
        :label="t('quicktune.switch.kind')"
        class="self-start"
      />
      <ul class="m-0 flex list-none flex-col gap-1 p-0">
        <li
          v-for="at in POSITIONS"
          :key="at"
          class="grid min-h-11 grid-cols-[7rem_minmax(0,1fr)_6rem] items-center gap-4 rounded-sm px-3 text-body-sm"
          :class="position === at ? 'bg-accent-soft' : ''"
          :data-testid="`tune-position-${at}`"
          :data-now="position === at"
        >
          <span class="font-semibold">{{ t(`firstSetup.switches.position.${at}`) }}</span>
          <span>{{ t(`quicktune.effect.${switchEffect(kind, at, param)}`) }}</span>
          <span class="text-right font-semibold"
            ><template v-if="position === at">{{ t('quicktune.switch.now') }}</template></span
          >
        </li>
      </ul>
      <p class="m-0 text-body-sm text-fg-muted">
        {{ t(live ? 'quicktune.switch.keepLow' : 'firstSetup.switches.noInput') }}
      </p>
    </ReviewAndWrite>
  </SettingsCard>
</template>
