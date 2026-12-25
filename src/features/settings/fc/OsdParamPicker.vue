<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { PopoverAnchor, PopoverContent, PopoverPortal, PopoverRoot } from 'reka-ui'
import { matchingNames, PARAM_NAME_MAX } from './osdMenuLine'

/** Picks one of the vehicle's parameters by typing part of its name. */
const props = defineProps<{ label: string; names: readonly string[]; value: string; disabled?: boolean }>()
const emit = defineEmits<{ pick: [name: string] }>()
const { t } = useI18n()

const id = useId()
const field = ref<HTMLElement | null>(null)
const open = ref(false)
const text = ref(props.value)
const active = ref(0)
watch(
  () => props.value,
  (value) => (text.value = value),
)

const typed = ref(false)
const matches = computed(() => matchingNames(props.names, typed.value ? text.value : ''))
watch(matches, () => (active.value = 0))

function show() {
  if (props.disabled || open.value) return
  typed.value = false
  open.value = true
}
function onInput() {
  typed.value = true
  open.value = true
}
function pick(name: string) {
  text.value = name
  open.value = false
  if (name !== props.value) emit('pick', name)
}
function onKeydown(event: KeyboardEvent) {
  const count = matches.value.length
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    if (!open.value) show()
    else if (count > 0) active.value = (active.value + (event.key === 'ArrowDown' ? 1 : count - 1)) % count
    document.getElementById(`${id}-${active.value}`)?.scrollIntoView?.({ block: 'nearest' })
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const name = open.value ? matches.value[active.value] : undefined
    if (name) pick(name)
  } else if (event.key === 'Escape' && (open.value || text.value !== props.value)) {
    event.preventDefault()
    event.stopPropagation()
    open.value = false
    text.value = props.value
  }
}
/** A name that was typed in full counts; anything else goes back to what the line had. */
function onBlur() {
  open.value = false
  const name = text.value.trim().toUpperCase()
  if (props.names.includes(name)) pick(name)
  else text.value = props.value
}
function onInteractOutside(event: Event) {
  const target = event.target as Node | null
  if (target && field.value?.contains(target)) event.preventDefault()
}
</script>

<template>
  <PopoverRoot v-model:open="open">
    <PopoverAnchor as-child>
      <div ref="field" class="flex flex-col gap-1.5">
        <label :for="id" class="text-label font-medium text-fg-muted">{{ label }}</label>
        <input
          :id="id"
          v-model="text"
          type="text"
          role="combobox"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          aria-autocomplete="list"
          aria-haspopup="listbox"
          :aria-expanded="open"
          :aria-controls="open ? `${id}-list` : undefined"
          :aria-activedescendant="open && matches.length > 0 ? `${id}-${active}` : undefined"
          :maxlength="PARAM_NAME_MAX"
          :placeholder="t('fc.osd.menu.search')"
          :disabled="disabled"
          class="min-h-hit w-full rounded-sm bg-surface-2 px-3 font-mono text-body-sm text-fg shadow-[inset_0_0_0_1px_var(--line)] placeholder:font-sans placeholder:text-fg-subtle disabled:opacity-60"
          data-testid="osd-param-search"
          @focus="($event.target as HTMLInputElement).select()"
          @click="show"
          @input="onInput"
          @keydown="onKeydown"
          @blur="onBlur"
        />
      </div>
    </PopoverAnchor>
    <PopoverPortal>
      <PopoverContent
        side="bottom"
        align="start"
        :side-offset="4"
        :collision-padding="12"
        class="z-[var(--z-popover)] max-h-[min(20rem,var(--reka-popover-content-available-height))] w-[max(var(--reka-popover-trigger-width),16rem)] scroll-y rounded-md bg-surface p-1 pr-0 shadow-lg ring-1 ring-line"
        @open-auto-focus.prevent
        @close-auto-focus.prevent
        @interact-outside="onInteractOutside"
        @mousedown.prevent
      >
        <div :id="`${id}-list`" role="listbox" :aria-label="label">
          <p v-if="matches.length === 0" class="m-0 px-2 py-3 text-body-sm text-fg-muted">
            {{ t('fc.osd.menu.noMatch') }}
          </p>
          <button
            v-for="(name, i) in matches"
            :id="`${id}-${i}`"
            :key="name"
            type="button"
            role="option"
            tabindex="-1"
            :aria-selected="name === value"
            class="flex min-h-hit w-full items-center rounded-sm px-3 text-left font-mono text-body-sm"
            :class="[i === active ? 'bg-surface-2' : '', name === value ? 'font-semibold text-accent' : '']"
            data-testid="osd-param-option"
            @mousedown.prevent
            @mouseenter="active = i"
            @click="pick(name)"
          >
            {{ name }}
          </button>
        </div>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>
