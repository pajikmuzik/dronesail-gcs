<script setup lang="ts">
import { computed } from 'vue'
import { LoaderCircle } from '@lucide/vue'

/**
 * Standard button. At most one `primary` per view; `danger` is reserved for
 * destructive or safety-critical actions.
 */
const props = withDefaults(
  defineProps<{
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger'
    size?: 'md' | 'lg'
    block?: boolean
    loading?: boolean
    disabled?: boolean
    type?: 'button' | 'submit'
  }>(),
  { variant: 'secondary', size: 'md', block: false, loading: false, disabled: false, type: 'button' },
)

const classes = computed(() => [
  'inline-flex items-center justify-center gap-2 font-medium select-none whitespace-nowrap',
  'transition-colors duration-[var(--dur-fast)] disabled:cursor-not-allowed disabled:opacity-50',
  props.size === 'lg' ? 'min-h-12 px-5 text-body rounded-md' : 'min-h-hit px-4 text-body-sm rounded-sm',
  props.block ? 'w-full' : '',
  {
    primary: 'bg-accent text-on-accent hover:bg-accent-hover',
    secondary: 'bg-surface-2 text-fg hover:bg-surface-3 shadow-[inset_0_0_0_1px_var(--line)]',
    ghost: 'bg-transparent text-fg hover:bg-surface-2',
    danger: 'bg-bad text-on-bad hover:bg-bad-hover',
  }[props.variant],
])
</script>

<template>
  <button :type="type" :class="classes" :disabled="disabled || loading" :aria-busy="loading || undefined">
    <LoaderCircle v-if="loading" class="size-4 animate-spin" aria-hidden="true" />
    <slot name="icon" />
    <slot />
  </button>
</template>
