<script setup lang="ts">
import { computed, useId } from 'vue'
import { SliderRange, SliderRoot, SliderThumb, SliderTrack } from 'reka-ui'

const props = withDefaults(
  defineProps<{ label: string; min: number; max: number; step?: number; unit?: string; decimals?: number }>(),
  { step: 1, unit: undefined, decimals: 0 },
)
const model = defineModel<number>({ required: true })
const id = useId()
const arrayModel = computed({
  get: () => [model.value],
  set: (value: number[] | undefined) => {
    if (value && value[0] !== undefined) model.value = value[0]
  },
})
const display = computed(() => model.value.toFixed(props.decimals))
</script>

<template>
  <div class="flex flex-col gap-1.5">
    <div class="flex items-baseline justify-between">
      <label :id="`${id}-label`" class="text-label font-medium text-fg-muted">{{ label }}</label>
      <span class="tabular text-body-sm font-medium"
        >{{ display }}<span v-if="unit" class="ml-1 text-fg-muted">{{ unit }}</span></span
      >
    </div>
    <SliderRoot
      v-model="arrayModel"
      :min="min"
      :max="max"
      :step="step"
      class="relative flex min-h-hit touch-none items-center select-none"
    >
      <SliderTrack class="relative h-1.5 grow rounded-pill bg-surface-3">
        <SliderRange class="absolute h-full rounded-pill bg-accent" />
      </SliderTrack>
      <SliderThumb
        :aria-labelledby="`${id}-label`"
        class="block size-6 rounded-full bg-white shadow-md ring-1 ring-line-strong"
      />
    </SliderRoot>
  </div>
</template>
