<script setup lang="ts">
import { computed } from 'vue'
import { useToastStore } from '../toasts'
import ToastItem from './ToastItem.vue'

/**
 * Renders toasts in two live regions: errors are announced assertively,
 * everything else politely.
 */
const toasts = useToastStore()
const errors = computed(() => toasts.items.filter((t) => t.tone === 'bad'))
const others = computed(() => toasts.items.filter((t) => t.tone !== 'bad'))
</script>

<template>
  <div
    data-toasts
    class="pointer-events-none fixed top-4 right-4 z-[var(--z-toast)] flex w-96 max-w-[calc(100vw-2rem)] flex-col gap-2"
  >
    <div aria-live="assertive" class="flex flex-col gap-2">
      <ToastItem v-for="toast in errors" :key="toast.id" :toast="toast" @dismiss="toasts.dismiss(toast.id)" />
    </div>
    <div aria-live="polite" class="flex flex-col gap-2">
      <ToastItem v-for="toast in others" :key="toast.id" :toast="toast" @dismiss="toasts.dismiss(toast.id)" />
    </div>
  </div>
</template>
