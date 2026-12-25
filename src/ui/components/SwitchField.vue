<script setup lang="ts">
import { useId } from 'vue'
import { SwitchRoot, SwitchThumb } from 'reka-ui'

defineProps<{ label: string; description?: string }>()
const model = defineModel<boolean>({ required: true })
const id = useId()
</script>

<template>
  <div class="flex min-h-hit items-center justify-between gap-4">
    <label :for="id" class="flex flex-col">
      <span class="text-body-sm font-medium">{{ label }}</span>
      <span v-if="description" class="text-caption text-fg-muted">{{ description }}</span>
    </label>
    <SwitchRoot
      :id="id"
      v-model="model"
      class="relative inline-flex h-7 w-12 shrink-0 items-center rounded-pill bg-surface-3 shadow-[inset_0_0_0_1px_var(--line)] transition-colors data-[state=checked]:bg-accent"
    >
      <SwitchThumb
        class="block size-5 translate-x-1 rounded-full bg-white shadow-sm transition-transform duration-[var(--dur-fast)] data-[state=checked]:translate-x-6"
      />
    </SwitchRoot>
  </div>
</template>
