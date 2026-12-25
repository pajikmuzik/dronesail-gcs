<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Check, ChevronDown, TriangleAlert } from '@lucide/vue'

/** What a screen can show: a tick to turn each on, its name and its place. */
export interface OsdListRow {
  id: string
  label: string
  /** Off for a row without a switch (the menu's Save button). */
  canSwitch: boolean
  on: boolean
  x: number
  y: number
  problem: string | null
}
export interface OsdListGroup {
  id: string
  label: string
  rows: readonly OsdListRow[]
}
defineProps<{ groups: readonly OsdListGroup[]; selected: string | null; disabled: boolean }>()
const emit = defineEmits<{ select: [id: string]; toggle: [id: string, on: boolean] }>()
const { t } = useI18n()

const closed = ref<ReadonlySet<string>>(new Set())
function fold(id: string) {
  const next = new Set(closed.value)
  if (!next.delete(id)) next.add(id)
  closed.value = next
}
const count = (g: OsdListGroup) => g.rows.filter((r) => r.on).length
</script>

<template>
  <div class="flex flex-col" data-testid="osd-list">
    <section v-for="g in groups" :key="g.id">
      <h3 class="m-0">
        <button
          type="button"
          class="flex min-h-hit w-full items-center gap-2 rounded-sm px-2 text-left text-body-sm font-semibold hover:bg-surface-2"
          :aria-expanded="!closed.has(g.id)"
          @click="fold(g.id)"
        >
          <ChevronDown
            class="size-4 shrink-0 text-fg-muted transition-transform"
            :class="closed.has(g.id) ? '-rotate-90' : ''"
            aria-hidden="true"
          />
          <span class="min-w-0 flex-1 truncate">{{ g.label }}</span>
          <span
            class="text-caption font-medium tabular-nums text-fg-muted"
            :aria-label="t('fc.osd.list.count', { on: count(g), all: g.rows.length })"
            >{{ count(g) }}/{{ g.rows.length }}</span
          >
        </button>
      </h3>
      <ul v-if="!closed.has(g.id)" class="m-0 list-none p-0">
        <li
          v-for="r in g.rows"
          :key="r.id"
          class="flex items-center rounded-sm"
          :class="r.id === selected ? 'bg-accent-soft' : 'hover:bg-surface-2'"
        >
          <button
            v-if="r.canSwitch"
            type="button"
            role="checkbox"
            :aria-checked="r.on"
            :aria-label="t('fc.osd.list.show', { name: r.label })"
            :disabled="disabled"
            class="inline-flex size-hit shrink-0 items-center justify-center disabled:cursor-not-allowed disabled:opacity-50"
            :data-testid="`osd-toggle-${r.id}`"
            @click="emit('toggle', r.id, !r.on)"
          >
            <span
              class="inline-flex size-5 items-center justify-center rounded-[4px]"
              :class="r.on ? 'bg-accent text-on-accent' : 'shadow-[inset_0_0_0_1.5px_var(--line-strong)]'"
              aria-hidden="true"
            >
              <Check v-if="r.on" class="size-3.5" />
            </span>
          </button>
          <span v-else class="size-hit shrink-0" />
          <button
            type="button"
            class="flex min-h-hit min-w-0 flex-1 items-center gap-2 pr-2 text-left text-body-sm"
            :aria-pressed="r.id === selected"
            :data-testid="`osd-pick-${r.id}`"
            @click="emit('select', r.id)"
          >
            <span
              class="line-clamp-2 min-w-0 flex-1 leading-tight [overflow-wrap:anywhere]"
              :class="r.on ? 'font-medium' : 'text-fg-muted'"
              :title="r.label"
              >{{ r.label }}</span
            >
            <span v-if="r.problem" class="shrink-0" :title="r.problem">
              <TriangleAlert class="size-4 text-warn" aria-hidden="true" />
              <span class="sr-only">{{ r.problem }}</span>
            </span>
            <span class="w-11 shrink-0 text-right text-caption tabular-nums text-fg-muted">{{
              `${r.x}, ${r.y}`
            }}</span>
          </button>
        </li>
      </ul>
    </section>
  </div>
</template>
