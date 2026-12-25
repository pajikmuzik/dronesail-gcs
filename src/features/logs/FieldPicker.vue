<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Check, ChevronRight } from '@lucide/vue'
import { AppButton, TextField } from '@/ui'
import { useVirtualRows } from '@/composables/useVirtualRows'
import type { LogMessage } from '@/services/logsApi'
import { MAX_FIELDS, fieldKey, useLogViewStore } from '@/stores/logView'
import { pickerRows } from './logData'
import { unitText } from './logText'

/** Messages of the log with their number fields; a tick plots a field. */
const props = defineProps<{ messages: readonly LogMessage[] }>()
const { t } = useI18n()
const view = useLogViewStore()

/** One touch target. */
const ROW_PX = 44

const search = ref('')
// Messages with something plotted start open.
const open = ref<ReadonlySet<string>>(new Set(view.plotted.map((f) => f.message)))
const rows = computed(() => pickerRows(props.messages, search.value, open.value))
const slots = computed(() => new Map(view.plotted.map((f) => [f.key, f.slot])))

const list = ref<HTMLElement | null>(null)
const { range, totalHeight, offset, reset } = useVirtualRows(
  list,
  computed(() => rows.value.length),
  ROW_PX,
)
watch(search, reset)

function toggleMessage(name: string) {
  const next = new Set(open.value)
  if (!next.delete(name)) next.add(name)
  open.value = next
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-2">
    <TextField
      v-model="search"
      :label="t('logs.fields.search')"
      :placeholder="t('logs.fields.placeholder')"
      data-testid="log-field-search"
    />
    <div class="flex h-hit shrink-0 items-center justify-between gap-2 pl-1 text-caption text-fg-muted">
      <span class="tabular" role="status">
        {{
          view.full
            ? t('logs.fields.limit', { max: MAX_FIELDS })
            : t('logs.fields.count', { count: view.plotted.length, max: MAX_FIELDS })
        }}
      </span>
      <AppButton variant="ghost" :disabled="view.plotted.length === 0" @click="view.clearFields()">
        {{ t('logs.fields.clear') }}
      </AppButton>
    </div>
    <p v-if="rows.length === 0" class="m-0 px-1 py-4 text-body-sm text-fg-muted">
      {{ t('logs.fields.none', { search }) }}
    </p>
    <div ref="list" class="-mr-(--scrollbar) min-h-0 flex-1 scroll-y" data-testid="log-fields">
      <div class="relative" :style="{ height: `${totalHeight}px` }">
        <div class="absolute inset-x-0" :style="{ transform: `translateY(${offset}px)` }">
          <template
            v-for="row in rows.slice(range.start, range.end)"
            :key="row.kind === 'message' ? row.name : fieldKey(row.ref)"
          >
            <button
              v-if="row.kind === 'message'"
              type="button"
              class="flex h-11 w-full items-center gap-2 rounded-sm px-1 text-left text-body-sm font-medium hover:bg-surface-2"
              :aria-expanded="row.open"
              :data-testid="`log-message-${row.name}`"
              @click="toggleMessage(row.name)"
            >
              <ChevronRight
                class="size-4 shrink-0 text-fg-subtle transition-transform duration-[var(--dur-fast)]"
                :class="{ 'rotate-90': row.open }"
                aria-hidden="true"
              />
              <span class="min-w-0 flex-1 truncate">{{ row.name }}</span>
              <span class="tabular text-caption font-normal text-fg-subtle">{{ row.count }}</span>
            </button>
            <button
              v-else
              type="button"
              role="checkbox"
              class="flex h-11 w-full items-center gap-2 rounded-sm pr-1 pl-7 text-left text-body-sm hover:bg-surface-2 disabled:cursor-not-allowed disabled:opacity-50"
              :aria-checked="slots.has(fieldKey(row.ref))"
              :aria-label="fieldKey(row.ref)"
              :disabled="view.full && !slots.has(fieldKey(row.ref))"
              :data-testid="`log-field-${fieldKey(row.ref)}`"
              @click="view.toggle(row.ref)"
            >
              <span
                class="grid size-4.5 shrink-0 place-items-center rounded-[4px]"
                :class="
                  slots.has(fieldKey(row.ref))
                    ? 'bg-accent text-on-accent'
                    : 'shadow-[inset_0_0_0_1.5px_var(--fg-subtle)]'
                "
                aria-hidden="true"
              >
                <Check v-if="slots.has(fieldKey(row.ref))" class="size-3.5" />
              </span>
              <span class="min-w-0 flex-1 truncate">{{ row.ref.field }}</span>
              <span class="text-caption text-fg-subtle">{{ unitText(row.unit) }}</span>
            </button>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>
