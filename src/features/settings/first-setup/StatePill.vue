<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { StatusPill } from '@/ui'
import type { CheckState } from './stepState'

/** A check's or step's state in words, always the same width, so rows stay lined up. */
defineProps<{ state: CheckState }>()
const { t } = useI18n()
const TONE = {
  done: 'ok',
  check: 'accent',
  todo: 'neutral',
  attention: 'warn',
  absent: 'neutral',
  unknown: 'neutral',
} as const
</script>

<template>
  <StatusPill
    class="w-44 whitespace-nowrap justify-center"
    :label="t(`firstSetup.state.${state}`)"
    :tone="TONE[state]"
  />
</template>
