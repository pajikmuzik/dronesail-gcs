<script setup lang="ts" generic="T extends string">
import { useId } from 'vue'
import {
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectScrollDownButton,
  SelectScrollUpButton,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from 'reka-ui'
import { ChevronDown, ChevronUp } from '@lucide/vue'
import FieldShell, { type HideLabel } from './FieldShell.vue'

withDefaults(
  defineProps<{
    label: string
    options: readonly { value: T; label: string }[]
    placeholder?: string
    hint?: string
    hideLabel?: HideLabel
    error?: string
  }>(),
  { placeholder: undefined, hint: undefined, error: undefined, hideLabel: false },
)
const model = defineModel<T | undefined>({ required: true })
const id = useId()
</script>

<template>
  <FieldShell :id="id" :label="label" :hint="hint" :error="error" :hide-label="hideLabel">
    <SelectRoot v-model="model">
      <SelectTrigger
        :id="id"
        class="flex min-h-hit items-center justify-between gap-2 rounded-sm bg-surface-2 px-3 text-left text-body-sm text-fg shadow-[inset_0_0_0_1px_var(--line)] data-[placeholder]:text-fg-subtle"
      >
        <SelectValue :placeholder="placeholder" />
        <ChevronDown class="size-4 text-fg-muted" aria-hidden="true" />
      </SelectTrigger>
      <SelectPortal>
        <SelectContent
          position="popper"
          :side-offset="6"
          :collision-padding="12"
          class="z-[var(--z-select)] max-h-[min(22rem,var(--reka-select-content-available-height))] min-w-[var(--reka-select-trigger-width)] overflow-hidden rounded-sm bg-surface p-1 shadow-lg"
        >
          <!-- A long list has arrows at its ends; the engine's own bar is hidden. -->
          <SelectScrollUpButton class="flex h-7 shrink-0 items-center justify-center text-fg-muted">
            <ChevronUp class="size-4" aria-hidden="true" />
          </SelectScrollUpButton>
          <SelectViewport>
            <SelectItem
              v-for="option in options"
              :key="option.value"
              :value="option.value"
              class="flex min-h-hit cursor-default items-center rounded-[calc(var(--r-sm)-2px)] px-3 text-body-sm outline-none data-[highlighted]:bg-surface-2 data-[state=checked]:font-semibold"
            >
              <SelectItemText>{{ option.label }}</SelectItemText>
            </SelectItem>
          </SelectViewport>
          <SelectScrollDownButton class="flex h-7 shrink-0 items-center justify-center text-fg-muted">
            <ChevronDown class="size-4" aria-hidden="true" />
          </SelectScrollDownButton>
        </SelectContent>
      </SelectPortal>
    </SelectRoot>
  </FieldShell>
</template>
