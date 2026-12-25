<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Star } from '@lucide/vue'
import { FAVOURITES, type ParamGroup } from './paramView'

/**
 * Parameter groups by name prefix, after "All" and the starred ones; picking
 * one narrows the table to it.
 */
defineProps<{ groups: ParamGroup[]; total: number; favourites: number }>()
const selected = defineModel<string | null>({ required: true })
const { t } = useI18n()
</script>

<template>
  <nav
    class="flex min-h-0 flex-col scroll-y rounded-md bg-surface py-1 pr-0.5 pl-1 shadow-[inset_0_0_0_1px_var(--line)]"
    :aria-label="t('params.groups.label')"
  >
    <button
      type="button"
      class="flex min-h-hit shrink-0 items-center justify-between gap-2 rounded-sm px-3 text-left text-body-sm hover:bg-surface-2"
      :class="selected === null ? 'bg-accent-soft font-medium text-accent hover:bg-accent-soft' : 'text-fg'"
      :aria-pressed="selected === null"
      @click="selected = null"
    >
      <span>{{ t('params.groups.all') }}</span>
      <span class="tabular-nums text-fg-muted">{{ total }}</span>
    </button>
    <button
      type="button"
      class="flex min-h-hit shrink-0 items-center justify-between gap-2 rounded-sm px-3 text-left text-body-sm hover:bg-surface-2"
      :class="
        selected === FAVOURITES ? 'bg-accent-soft font-medium text-accent hover:bg-accent-soft' : 'text-fg'
      "
      :aria-pressed="selected === FAVOURITES"
      data-testid="param-group-favourites"
      @click="selected = FAVOURITES"
    >
      <span class="flex items-center gap-1.5">
        <Star class="size-3.5" aria-hidden="true" />{{ t('params.groups.favourites') }}
      </span>
      <span class="tabular-nums text-fg-muted">{{ favourites }}</span>
    </button>
    <div class="mx-3 my-1 shrink-0 border-t border-line" aria-hidden="true" />
    <button
      v-for="g in groups"
      :key="g.id"
      type="button"
      class="flex min-h-hit shrink-0 items-center justify-between gap-2 rounded-sm px-3 text-left text-body-sm hover:bg-surface-2"
      :class="selected === g.id ? 'bg-accent-soft font-medium text-accent hover:bg-accent-soft' : 'text-fg'"
      :aria-pressed="selected === g.id"
      @click="selected = g.id"
    >
      <span class="truncate">{{ g.id }}</span>
      <span class="flex shrink-0 items-center gap-2 tabular-nums">
        <span
          v-if="g.changed > 0"
          class="text-accent"
          :title="t('params.groups.changed', { count: g.changed })"
          :aria-label="t('params.groups.changed', { count: g.changed })"
          >{{ g.changed }}</span
        >
        <span class="text-fg-muted">{{ g.count }}</span>
      </span>
    </button>
  </nav>
</template>
