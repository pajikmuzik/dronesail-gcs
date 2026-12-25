<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, HoldButton, NumberField, SelectField, SwitchField } from '@/ui'
import type { OsdMenuKind, OsdMenuLine } from '@/services/osdApi'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import { ARMED_HOLD_MS } from '../parameters/useParamEdit'
import OsdParamPicker from './OsdParamPicker.vue'
import {
  differs,
  draftOf,
  draftProblem,
  lineOf,
  OSD_MENU_KINDS,
  suggest,
  type MenuDraft,
} from './osdMenuLine'

/**
 * Which parameter one line of a menu changes, and how far. Nothing is sent
 * until the pilot presses Write (holds it when armed): a line is one message
 * with five values, not a parameter.
 */
const props = defineProps<{
  line: number
  current: OsdMenuLine | null
  armed: boolean
  locked: boolean
  writing: boolean
}>()
const emit = defineEmits<{ write: [to: OsdMenuLine, held: boolean] }>()
const { t } = useI18n()
const params = useParamsStore()
const metaStore = useParamMetaStore()

const list = computed(() => params.current?.params ?? [])
const names = computed(() => list.value.map((p) => p.name).sort())
const known = computed(() => new Set(names.value))
const isPlane = computed(() => known.value.has('FS_SHORT_ACTN'))

const draft = ref<MenuDraft>(draftOf(props.current))
// By content: reading the same line again keeps what the pilot entered.
watch(
  () => JSON.stringify([props.line, props.current]),
  () => (draft.value = draftOf(props.current)),
)

const problem = computed(() => draftProblem(draft.value, known.value))
const changed = computed(() => differs(draft.value, props.current))
const blocked = computed(() => props.locked || props.writing || !changed.value || problem.value !== null)
const kinds = computed(() =>
  OSD_MENU_KINDS.map((value) => ({ value, label: t(`fc.osd.menu.kind.${value}`) })),
)

function pickParam(name: string) {
  const param = list.value.find((p) => p.name === name)
  if (param) draft.value = suggest(param, metaStore.of(name), isPlane.value)
}
function pickKind(kind: OsdMenuKind | undefined) {
  // The lists bring their own range (`AP_OSD_ParamSetting::set_from_metadata`).
  if (kind) draft.value = { ...draft.value, kind, automatic: kind !== 'number' || draft.value.automatic }
}
function write(held: boolean) {
  if (!blocked.value) emit('write', lineOf(draft.value), held)
}
const RANGE = ['min', 'max', 'increment'] as const
</script>

<template>
  <div class="flex flex-col gap-3 border-t border-line pt-4" data-testid="osd-line-editor">
    <h3 class="m-0 text-body font-semibold">{{ t('fc.osd.menu.lineTitle', { line }) }}</h3>
    <div class="grid grid-cols-2 gap-3">
      <OsdParamPicker
        :label="t('fc.osd.menu.param')"
        :names="names"
        :value="draft.param"
        :disabled="writing"
        @pick="pickParam"
      />
      <SelectField
        :model-value="draft.kind"
        :label="t('fc.osd.menu.kindLabel')"
        :options="kinds"
        @update:model-value="pickKind"
      />
    </div>
    <SwitchField
      :model-value="draft.automatic"
      :label="t('fc.osd.menu.automatic')"
      :description="t(draft.kind === 'number' ? 'fc.osd.menu.automaticHint' : 'fc.osd.menu.automaticList')"
      @update:model-value="draft = { ...draft, automatic: $event || draft.kind !== 'number' }"
    />
    <!-- Always there, so nothing below moves when the vehicle chooses the range. -->
    <fieldset
      class="m-0 grid min-w-0 grid-cols-3 gap-3 border-0 p-0"
      :class="draft.automatic ? 'pointer-events-none opacity-50' : ''"
      :inert="draft.automatic"
    >
      <NumberField
        v-for="key in RANGE"
        :key="key"
        v-model="draft[key]"
        :label="t(`fc.osd.menu.${key}`)"
        :step="draft.increment || 1"
      />
    </fieldset>
    <div class="flex min-h-hit items-center gap-3">
      <p class="m-0 min-w-0 flex-1 text-body-sm text-fg-muted" role="status">
        <span v-if="problem && changed && draft.param" class="text-bad">{{
          t(`fc.osd.menu.problem.${problem}`)
        }}</span>
        <template v-else>{{ t('fc.osd.menu.readBack') }}</template>
      </p>
      <HoldButton
        v-if="armed"
        class="min-w-36"
        :label="t('params.row.hold')"
        :hold-ms="ARMED_HOLD_MS"
        :disabled="blocked"
        data-testid="osd-line-hold"
        @confirm="write(true)"
      />
      <AppButton
        v-else
        variant="primary"
        class="min-w-36"
        :loading="writing"
        :disabled="blocked"
        data-testid="osd-line-write"
        @click="write(false)"
      >
        {{ t('fc.osd.menu.write', { line }) }}
      </AppButton>
    </div>
  </div>
</template>
