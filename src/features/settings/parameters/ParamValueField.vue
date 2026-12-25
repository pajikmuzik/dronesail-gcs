<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { PopoverAnchor, PopoverContent, PopoverPortal, PopoverRoot } from 'reka-ui'
import { Check, ChevronDown } from '@lucide/vue'
import type { ParamMeta, ParamType } from '@/services/paramsApi'
import { hasBit, hasOptions, listedOptions, matchingOptions, readParamInput, withBit } from './paramView'

/**
 * A parameter's value, edited in place: type a number, pick a listed option
 * from the dropdown (or type part of its name), or tick bits of a bitmask.
 * Only changes the draft text and says when the pilot is done with it
 * (Enter, an option picked, focus gone); writing is the row's job.
 */
const props = defineProps<{
  /** Accessible name, e.g. "Value of ACRO_TRAINER". */
  label: string
  type: ParamType
  meta: ParamMeta | undefined
  invalid?: boolean
  changed?: boolean
  disabled?: boolean
  describedby?: string
}>()
const text = defineModel<string>({ required: true })
const emit = defineEmits<{
  /** Enter with no option to pick. */
  commit: []
  /** An option was picked from the list. */
  pick: []
  /** Focus left the field for another part of the app (not the window losing focus). */
  leave: []
  cancel: []
}>()
const { t } = useI18n()

const id = useId()
const listId = `${id}-list`
const input = ref<HTMLInputElement | null>(null)
const field = ref<HTMLElement | null>(null)
const open = ref(false)
/** The pilot typed since the list opened: filter it by what was typed. */
const filtering = ref(false)
const active = ref(0)

const bits = computed(() => props.meta?.bits ?? [])
const isBitmask = computed(() => bits.value.length > 0)
const listed = computed(() => hasOptions(props.meta))
const hasList = computed(() => listed.value || isBitmask.value)
const options = computed(() =>
  filtering.value ? matchingOptions(text.value, props.meta) : listedOptions(props.meta),
)
/**
 * Room for the longest number in the list (a baud rate can have 8 digits), so
 * it never runs into its name. From the whole list, not the filtered one: the
 * names must not move while the pilot types.
 */
const valueWidth = computed(() => {
  const longest = Math.max(0, ...listedOptions(props.meta).map((o) => String(o.value).length))
  // One digit spare: `ch` is a little narrower than a tabular digit.
  return `max(2.5rem, ${longest + 1}ch)`
})
const units = computed(() => (listed.value ? null : (props.meta?.units ?? null)))
const numeric = computed(() => {
  const read = readParamInput(text.value, props.type, props.meta)
  return 'value' in read ? read.value : null
})

watch(options, () => (active.value = 0))

function onInput() {
  if (!listed.value) return
  filtering.value = true
  // Letters search the option names; digits are a value of their own.
  open.value = /[a-z]/i.test(text.value) && options.value.length > 0
}

/** A click anywhere in a field with a list opens it, like a dropdown; typing still works. */
function openList() {
  if (!hasList.value || props.disabled || open.value) return
  filtering.value = false
  open.value = true
}

function toggle() {
  filtering.value = false
  open.value = !open.value
  input.value?.focus()
}

function pick(value: number, label: string) {
  text.value = `${value}: ${label}`
  open.value = false
  filtering.value = false
  input.value?.focus()
  emit('pick')
}

/**
 * Bits can be ticked from an empty field (no bits) or a readable number. Text
 * that is not a number is the pilot's to fix: ticking a bit would replace it
 * with that one bit and silently drop the rest of what they meant.
 */
const canTickBits = computed(() => numeric.value !== null || text.value.trim() === '')

function toggleBit(bit: number) {
  if (!canTickBits.value) return
  const base = numeric.value ?? 0
  text.value = String(withBit(base, bit, !hasBit(base, bit), props.type))
}

const isSet = (bit: number) => numeric.value !== null && hasBit(numeric.value, bit)

/** Items the arrow keys move through: the bits of a bitmask, or the listed options. */
const itemCount = computed(() => (isBitmask.value ? bits.value.length : options.value.length))

function onKeydown(event: KeyboardEvent) {
  const count = itemCount.value
  switch (event.key) {
    case ' ': {
      // In an open bit list, Space ticks the highlighted bit (a number has no spaces to type).
      const bit = open.value && isBitmask.value ? bits.value[active.value] : undefined
      if (!bit) return
      event.preventDefault()
      toggleBit(bit.bit)
      return
    }
    case 'ArrowDown':
    case 'ArrowUp':
      if (!hasList.value) return
      event.preventDefault()
      if (!open.value) {
        // Open the whole list, as a click does, not one still filtered by earlier typing.
        filtering.value = false
        active.value = 0
        open.value = true
        return
      }
      if (count > 0) active.value = (active.value + (event.key === 'ArrowDown' ? 1 : count - 1)) % count
      return
    case 'Enter': {
      event.preventDefault()
      const option = open.value ? options.value[active.value] : undefined
      if (option) {
        pick(option.value, option.label)
      } else {
        open.value = false
        emit('commit')
      }
      return
    }
    case 'Escape':
      event.preventDefault()
      if (open.value) open.value = false
      else emit('cancel')
      return
  }
}

/**
 * Focus left the field (Tab, another row): its list goes too. The list's own
 * items keep focus here. Switching to another window also blurs the field,
 * but that is not the pilot finishing the edit, so it is not reported.
 */
function onBlur() {
  open.value = false
  filtering.value = false
  if (document.hasFocus()) emit('leave')
}

/** Clicks on the field itself must not close the list it anchors. */
function onInteractOutside(event: Event) {
  const target = event.target as Node | null
  if (target && field.value?.contains(target)) event.preventDefault()
}

defineExpose({ focus: () => input.value?.focus() })
</script>

<template>
  <PopoverRoot v-model:open="open">
    <PopoverAnchor as-child>
      <div
        ref="field"
        class="flex min-h-hit w-full min-w-0 items-center rounded-sm bg-surface-2 text-body-sm"
        :class="[
          invalid
            ? 'shadow-[inset_0_0_0_1.5px_var(--bad)]'
            : changed
              ? 'shadow-[inset_0_0_0_1.5px_var(--accent)]'
              : 'shadow-[inset_0_0_0_1px_var(--line)] focus-within:shadow-[inset_0_0_0_1.5px_var(--accent)]',
          disabled ? 'opacity-60' : '',
        ]"
      >
        <input
          ref="input"
          v-model="text"
          type="text"
          autocomplete="off"
          spellcheck="false"
          :role="hasList ? 'combobox' : undefined"
          :aria-expanded="hasList ? open : undefined"
          :aria-haspopup="hasList ? 'listbox' : undefined"
          :aria-controls="hasList && open ? listId : undefined"
          :aria-autocomplete="listed ? 'list' : undefined"
          :aria-activedescendant="open && itemCount > 0 ? `${listId}-${active}` : undefined"
          :aria-label="label"
          :aria-invalid="invalid || undefined"
          :aria-describedby="describedby"
          :disabled="disabled"
          class="h-hit min-w-0 flex-1 truncate bg-transparent pr-1 pl-3 tabular-nums text-fg outline-none"
          :class="[
            changed ? 'font-semibold' : '',
            listed ? 'text-left' : 'text-right',
            hasList || units ? '' : 'pr-3',
          ]"
          data-testid="param-value"
          @focus="input?.select()"
          @click="openList"
          @input="onInput"
          @keydown="onKeydown"
          @blur="onBlur"
        />
        <span v-if="units" class="shrink-0 pr-3 text-caption text-fg-muted">{{ units }}</span>
        <button
          v-if="hasList"
          type="button"
          tabindex="-1"
          class="inline-flex h-hit w-10 shrink-0 items-center justify-center rounded-r-sm text-fg-muted hover:text-fg"
          :aria-label="t('params.row.showOptions')"
          :disabled="disabled"
          data-testid="param-options"
          @mousedown.prevent
          @click="toggle"
        >
          <ChevronDown class="size-4" aria-hidden="true" />
        </button>
      </div>
    </PopoverAnchor>
    <PopoverPortal>
      <PopoverContent
        side="bottom"
        align="end"
        :side-offset="4"
        :collision-padding="12"
        class="z-[var(--z-popover)] max-h-[min(22rem,var(--reka-popover-content-available-height))] w-[max(var(--reka-popover-trigger-width),18rem)] scroll-y rounded-md bg-surface p-1 pr-0 shadow-lg ring-1 ring-line"
        @open-auto-focus.prevent
        @close-auto-focus.prevent
        @interact-outside="onInteractOutside"
        @mousedown.prevent
      >
        <!-- A bitmask is a multi-select list: arrows move, Space or a click ticks a bit. -->
        <div v-if="isBitmask" :id="listId" role="listbox" aria-multiselectable="true" :aria-label="label">
          <button
            v-for="(b, i) in bits"
            :id="`${listId}-${i}`"
            :key="b.bit"
            type="button"
            role="option"
            tabindex="-1"
            :aria-selected="isSet(b.bit)"
            :aria-disabled="!canTickBits || undefined"
            class="flex min-h-hit w-full items-center gap-2 rounded-sm px-2 text-left text-body-sm hover:bg-surface-2"
            :class="[i === active ? 'bg-surface-2' : '', canTickBits ? '' : 'opacity-50']"
            data-testid="param-bit"
            @mousedown.prevent
            @mouseenter="active = i"
            @click="toggleBit(b.bit)"
          >
            <span
              class="inline-flex size-5 shrink-0 items-center justify-center rounded-[4px]"
              :class="
                isSet(b.bit) ? 'bg-accent text-on-accent' : 'shadow-[inset_0_0_0_1.5px_var(--line-strong)]'
              "
              aria-hidden="true"
            >
              <Check v-if="isSet(b.bit)" class="size-3.5" />
            </span>
            <span class="min-w-0 flex-1">{{ b.label }}</span>
            <span class="shrink-0 text-caption tabular-nums text-fg-muted">{{ 2 ** b.bit }}</span>
          </button>
        </div>
        <div v-else :id="listId" role="listbox" :aria-label="label">
          <p v-if="options.length === 0" class="m-0 px-2 py-3 text-body-sm text-fg-muted">
            {{ t('params.row.noOption') }}
          </p>
          <button
            v-for="(o, i) in options"
            :id="`${listId}-${i}`"
            :key="o.value"
            type="button"
            role="option"
            tabindex="-1"
            :aria-selected="numeric === o.value"
            class="flex min-h-hit w-full items-center gap-3 rounded-sm px-2 text-left text-body-sm"
            :class="[
              i === active ? 'bg-surface-2' : '',
              numeric === o.value ? 'font-semibold text-accent' : '',
            ]"
            data-testid="param-option"
            @mousedown.prevent
            @mouseenter="active = i"
            @click="pick(o.value, o.label)"
          >
            <span
              class="shrink-0 text-right font-normal tabular-nums text-fg-muted"
              :style="{ width: valueWidth }"
              data-testid="param-option-value"
              >{{ o.value }}</span
            >
            <span class="min-w-0 flex-1">{{ o.label }}</span>
            <Check v-if="numeric === o.value" class="size-4 shrink-0" aria-hidden="true" />
          </button>
        </div>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>
