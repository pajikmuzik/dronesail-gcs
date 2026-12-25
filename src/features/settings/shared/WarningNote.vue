<script setup lang="ts">
import { TriangleAlert } from '@lucide/vue'

/** A standing caution at the top of a settings page, with an icon so it is never colour alone. */
defineProps<{ title: string }>()
</script>

<template>
  <div class="flex items-start gap-3 rounded-md bg-warn-soft px-4 py-3 text-body-sm" role="note">
    <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warn" aria-hidden="true" />
    <div class="flex min-w-0 flex-col gap-0.5">
      <span class="font-semibold text-warn">{{ title }}</span>
      <span class="text-fg"><slot /></span>
    </div>
  </div>
</template>
