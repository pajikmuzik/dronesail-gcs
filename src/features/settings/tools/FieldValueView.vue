<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { FieldValue } from '@/services/inspectorApi'
import UnderscoreName from './UnderscoreName.vue'

/** One MAVLink field exactly as sent: no unit, no "unknown" value interpreted. */
defineProps<{ value: FieldValue }>()
const { t } = useI18n()

/** Shown while a list is folded. */
const PREVIEW = 4
const preview = (items: string[]) =>
  items.slice(0, PREVIEW).join(', ') + (items.length > PREVIEW ? ', …' : '')
</script>

<template>
  <span v-if="value.kind === 'number'" class="font-medium break-all tabular-nums">{{ value.text }}</span>
  <span v-else-if="value.kind === 'enum'" class="font-medium break-words"
    ><UnderscoreName :name="value.name"
  /></span>
  <span v-else-if="value.kind === 'text'" class="font-medium break-words">{{
    value.text || t('tools.inspector.emptyText')
  }}</span>
  <span v-else-if="value.kind === 'flags'" class="flex min-w-0 flex-col gap-0.5">
    <span class="font-medium tabular-nums">{{ value.hex }}</span>
    <span v-for="name in value.names" :key="name" class="text-caption break-words text-fg-muted"
      ><UnderscoreName :name="name"
    /></span>
  </span>
  <span v-else-if="value.kind === 'unreadable'" class="text-warn">{{ t('tools.inspector.unreadable') }}</span>
  <details v-else class="min-w-0">
    <summary class="flex min-h-hit cursor-pointer items-center gap-2">
      <span class="shrink-0 text-accent">{{ t('tools.inspector.list', { count: value.items.length }) }}</span>
      <span class="truncate text-fg-muted tabular-nums">{{ preview(value.items) }}</span>
    </summary>
    <ol class="m-0 grid list-none grid-cols-[repeat(auto-fill,minmax(6rem,1fr))] gap-x-3 p-0 pb-2">
      <li v-for="(item, i) in value.items" :key="i" class="flex gap-2 tabular-nums">
        <span class="text-fg-subtle">{{ i }}</span><span class="font-medium break-all">{{ item }}</span>
      </li>
    </ol>
  </details>
</template>
