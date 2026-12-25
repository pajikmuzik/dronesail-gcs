<script setup lang="ts">
import { useId } from 'vue'
import FieldShell from './FieldShell.vue'

withDefaults(defineProps<{ label: string; placeholder?: string; hint?: string; error?: string }>(), {
  placeholder: undefined,
  hint: undefined,
  error: undefined,
})
const model = defineModel<string>({ required: true })
const id = useId()
</script>

<template>
  <FieldShell :id="id" :label="label" :hint="hint" :error="error">
    <input
      :id="id"
      v-model="model"
      type="text"
      autocomplete="off"
      spellcheck="false"
      :placeholder="placeholder"
      :aria-invalid="!!error || undefined"
      :aria-describedby="error ? `${id}-error` : hint ? `${id}-hint` : undefined"
      class="min-h-hit rounded-sm bg-surface-2 px-3 text-body-sm text-fg shadow-[inset_0_0_0_1px_var(--line)] placeholder:text-fg-subtle aria-invalid:shadow-[inset_0_0_0_1px_var(--bad)]"
    />
  </FieldShell>
</template>
