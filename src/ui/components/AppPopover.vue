<script setup lang="ts">
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from 'reka-ui'

/** Floating panel anchored to a trigger. Glass surface, Esc / outside click closes. */
withDefaults(
  defineProps<{
    side?: 'top' | 'bottom' | 'left' | 'right'
    align?: 'start' | 'center' | 'end'
    label?: string
  }>(),
  { side: 'top', align: 'center', label: undefined },
)
const open = defineModel<boolean>('open', { default: false })
</script>

<template>
  <PopoverRoot v-model:open="open">
    <PopoverTrigger as-child><slot name="trigger" /></PopoverTrigger>
    <PopoverPortal>
      <PopoverContent
        :side="side"
        :align="align"
        :side-offset="12"
        :collision-padding="12"
        :aria-label="label"
        class="z-[var(--z-popover)] max-h-[var(--reka-popover-content-available-height)] scroll-y rounded-md bg-glass p-4 pr-1.5 shadow-lg backdrop-blur-xl backdrop-saturate-150"
      >
        <slot />
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>
