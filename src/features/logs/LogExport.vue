<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { FileDown } from '@lucide/vue'
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui'
import { AppButton, AppPopover, SegmentedControl, TextField } from '@/ui'
import type { LogMessage } from '@/services/logsApi'
import { useLogViewStore } from '@/stores/logView'

/** Saves the plotted fields, or everything of one message, as CSV. */
const props = defineProps<{ messages: readonly LogMessage[] }>()
const { t } = useI18n()
const view = useLogViewStore()

const open = ref(false)
const saving = ref(false)
const what = ref<'plotted' | 'message'>('plotted')
const part = ref<'whole' | 'visible'>('whole')
const search = ref('')
const message = ref<string | null>(null)

const whatOptions = computed(() => [
  { value: 'plotted' as const, label: t('logs.export.plotted') },
  { value: 'message' as const, label: t('logs.export.message') },
])
const partOptions = computed(() => [
  { value: 'whole' as const, label: t('logs.export.whole') },
  { value: 'visible' as const, label: t('logs.export.visible'), disabled: !view.zoomed },
])
const visibleOnly = computed(() => part.value === 'visible' && view.zoomed)
const found = computed(() => {
  const text = search.value.trim().toLowerCase()
  return props.messages.filter((m) => m.name.toLowerCase().includes(text))
})
const ready = computed(() => (what.value === 'plotted' ? view.plotted.length > 0 : message.value !== null))

async function save() {
  const fields = view.plotted.map((f) => ({ message: f.message, field: f.field }))
  saving.value = true
  const saved = await view.exportCsv(
    what.value === 'message' && message.value !== null
      ? { kind: 'message', message: message.value }
      : { kind: 'fields', fields },
    visibleOnly.value,
  )
  saving.value = false
  if (saved) open.value = false
}
</script>

<template>
  <AppPopover v-model:open="open" side="bottom" align="end" :label="t('logs.export.title')">
    <template #trigger>
      <AppButton data-testid="log-export">
        <template #icon><FileDown class="size-4" aria-hidden="true" /></template>
        {{ t('logs.view.export') }}
      </AppButton>
    </template>
    <div class="flex w-80 flex-col gap-4">
      <h2 class="m-0 text-title-sm font-semibold">{{ t('logs.export.title') }}</h2>
      <SegmentedControl
        v-model="what"
        :options="whatOptions"
        :label="t('logs.export.what')"
        class="*:flex-1"
      />
      <p v-if="what === 'plotted'" class="m-0 text-body-sm [overflow-wrap:anywhere] text-fg-muted">
        {{
          view.plotted.length > 0 ? view.plotted.map((f) => f.key).join(', ') : t('logs.view.noPlotsTitle')
        }}
      </p>
      <template v-else>
        <TextField v-model="search" :label="t('logs.export.search')" />
        <RadioGroupRoot
          v-model="message"
          class="-mr-(--scrollbar) h-44 scroll-y"
          :aria-label="t('logs.export.message')"
        >
          <RadioGroupItem
            v-for="m in found"
            :key="m.name"
            :value="m.name"
            class="flex min-h-hit w-full items-center justify-between gap-2 rounded-sm px-3 text-left text-body-sm hover:bg-surface-2"
            :class="{ 'bg-accent-soft font-medium text-accent': message === m.name }"
          >
            <span class="truncate">{{ m.name }}</span>
            <span class="tabular shrink-0 text-caption text-fg-muted">
              {{ t('logs.export.rows', { count: m.count }) }}
            </span>
          </RadioGroupItem>
        </RadioGroupRoot>
      </template>
      <SegmentedControl
        :model-value="visibleOnly ? 'visible' : 'whole'"
        :options="partOptions"
        :label="t('logs.export.part')"
        class="*:flex-1"
        @update:model-value="part = $event"
      />
      <p class="m-0 text-caption text-fg-muted">{{ t('logs.export.note') }}</p>
      <AppButton variant="primary" block :disabled="!ready" :loading="saving" @click="save">
        {{ t('logs.export.save') }}
      </AppButton>
    </div>
  </AppPopover>
</template>
