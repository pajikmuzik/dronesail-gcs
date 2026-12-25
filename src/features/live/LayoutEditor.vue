<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowDown, ArrowUp, Plus, X } from '@lucide/vue'
import { AppButton, AppDialog, IconButton } from '@/ui'

export interface LayoutItem {
  id: string
  label: string
  hint?: string
}

/**
 * Picks and orders the items of a customisable panel (tiles, action
 * buttons). Changes apply only on Save. Touch-friendly: every control is a
 * 44 px button, no drag and drop needed.
 */
const props = defineProps<{
  title: string
  description: string
  items: readonly LayoutItem[]
  selected: readonly string[]
  defaults: readonly string[]
}>()
const open = defineModel<boolean>('open', { required: true })
const emit = defineEmits<{ save: [ids: string[]] }>()
const { t } = useI18n()

const draft = ref<string[]>([])
watch(open, (isOpen) => isOpen && (draft.value = [...props.selected]), { immediate: true })

const byId = computed(() => new Map(props.items.map((item) => [item.id, item])))
const shown = computed(() => draft.value.flatMap((id) => byId.value.get(id) ?? []))
const available = computed(() => props.items.filter((item) => !draft.value.includes(item.id)))

function move(index: number, by: -1 | 1) {
  const next = [...draft.value]
  const [item] = next.splice(index, 1)
  if (item === undefined) return
  next.splice(index + by, 0, item)
  draft.value = next
}
function remove(id: string) {
  draft.value = draft.value.filter((d) => d !== id)
}
function add(id: string) {
  draft.value = [...draft.value, id]
}
function save() {
  emit('save', [...draft.value])
  open.value = false
}
</script>

<template>
  <AppDialog v-model:open="open" :title="title" :description="description" width="lg">
    <div class="grid grid-cols-2 gap-4" data-testid="layout-editor">
      <section class="flex min-w-0 flex-col gap-1">
        <h3 class="m-0 px-1 text-label font-semibold text-fg-muted">
          {{ t('layoutEditor.shown', { count: shown.length }) }}
        </h3>
        <p v-if="shown.length === 0" class="m-0 px-1 py-2 text-body-sm text-fg-muted">
          {{ t('layoutEditor.noneShown') }}
        </p>
        <ol class="m-0 flex list-none flex-col gap-1 p-0">
          <li
            v-for="(item, index) in shown"
            :key="item.id"
            class="flex items-center gap-1 rounded-sm bg-surface-2 py-0.5 pl-3"
            :data-shown="item.id"
          >
            <span class="min-w-0 flex-1 text-body-sm break-words">{{ item.label }}</span>
            <IconButton
              :label="t('layoutEditor.moveUp', { item: item.label })"
              :class="{ invisible: index === 0 }"
              @click="move(index, -1)"
            >
              <ArrowUp class="size-4" aria-hidden="true" />
            </IconButton>
            <IconButton
              :label="t('layoutEditor.moveDown', { item: item.label })"
              :class="{ invisible: index === shown.length - 1 }"
              @click="move(index, 1)"
            >
              <ArrowDown class="size-4" aria-hidden="true" />
            </IconButton>
            <IconButton :label="t('layoutEditor.remove', { item: item.label })" @click="remove(item.id)">
              <X class="size-4" aria-hidden="true" />
            </IconButton>
          </li>
        </ol>
      </section>
      <section class="flex min-w-0 flex-col gap-1">
        <h3 class="m-0 px-1 text-label font-semibold text-fg-muted">{{ t('layoutEditor.available') }}</h3>
        <p v-if="available.length === 0" class="m-0 px-1 py-2 text-body-sm text-fg-muted">
          {{ t('layoutEditor.allShown') }}
        </p>
        <ul class="m-0 flex list-none flex-col gap-1 p-0">
          <li v-for="item in available" :key="item.id">
            <button
              type="button"
              class="flex min-h-hit w-full items-center gap-2 rounded-sm px-3 py-1.5 text-left hover:bg-surface-2"
              :data-available="item.id"
              @click="add(item.id)"
            >
              <Plus class="size-4 shrink-0 text-accent" aria-hidden="true" />
              <span class="flex min-w-0 flex-col">
                <span class="text-body-sm break-words">{{ item.label }}</span>
                <span v-if="item.hint" class="text-caption break-words text-fg-muted">{{ item.hint }}</span>
              </span>
            </button>
          </li>
        </ul>
      </section>
    </div>
    <!-- Warnings about the current draft, always in view above the buttons. -->
    <template v-if="$slots.default" #notice><slot :ids="draft" /></template>
    <template #footer>
      <AppButton variant="ghost" class="mr-auto" @click="draft = [...defaults]">
        {{ t('layoutEditor.reset') }}
      </AppButton>
      <AppButton variant="ghost" @click="open = false">{{ t('common.cancel') }}</AppButton>
      <AppButton variant="primary" data-testid="layout-save" @click="save">{{ t('common.save') }}</AppButton>
    </template>
  </AppDialog>
</template>
