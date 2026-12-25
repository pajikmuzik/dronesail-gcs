<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { PopoverAnchor, PopoverContent, PopoverPortal, PopoverRoot } from 'reka-ui'
import type { FirmwareBoard } from '@/services/firmwareApi'
import { MAX_BOARDS_SHOWN, matchingBoards } from './firmwareView'

/** Picks one of ArduPilot's boards (about 350) by typing part of its name, maker or number. */
const props = defineProps<{ boards: readonly FirmwareBoard[]; value: string | null; hint?: string }>()
const emit = defineEmits<{ pick: [platform: string] }>()
const { t } = useI18n()

const id = useId()
const field = ref<HTMLElement | null>(null)
const open = ref(false)
const text = ref(props.value ?? '')
const typed = ref(false)
const active = ref(0)
const reset = () => (text.value = props.value ?? '')
watch(() => props.value, reset)

const matches = computed(() => matchingBoards(props.boards, typed.value ? text.value : ''))
const shown = computed(() => matches.value.slice(0, MAX_BOARDS_SHOWN))
/** The chosen board, or none: Enter without a move or a letter changes nothing. */
const start = () => (typed.value ? 0 : shown.value.findIndex((b) => b.platform === props.value))
const scrollToActive = () =>
  document.getElementById(`${id}-${active.value}`)?.scrollIntoView?.({ block: 'nearest' })
watch(matches, () => (active.value = start()))

function show() {
  if (open.value) return
  typed.value = false
  active.value = start()
  open.value = true
  void nextTick(scrollToActive)
}
function onInput() {
  typed.value = true
  open.value = true
}
function pick(platform: string) {
  text.value = platform
  open.value = false
  if (platform !== props.value) emit('pick', platform)
}
function onKeydown(event: KeyboardEvent) {
  const count = shown.value.length
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    if (!open.value) show()
    else if (count > 0)
      active.value =
        event.key === 'ArrowDown'
          ? (active.value + 1) % count
          : (Math.max(active.value, 0) + count - 1) % count
    scrollToActive()
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const board = open.value ? shown.value[active.value] : undefined
    if (board) pick(board.platform)
  } else if (event.key === 'Escape' && open.value) {
    event.preventDefault()
    event.stopPropagation()
    open.value = false
    reset()
  }
}
/** Only a name from the list counts; anything else goes back to what was chosen. */
function onBlur() {
  open.value = false
  const name = text.value.trim().toLowerCase()
  const board = props.boards.find((b) => b.platform.toLowerCase() === name)
  if (board) pick(board.platform)
  else reset()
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
        <label :for="id" class="text-label font-medium text-fg-muted">{{
          t('firmware.file.boardType')
        }}</label>
        <input
          :id="id"
          v-model="text"
          type="text"
          role="combobox"
          autocomplete="off"
          spellcheck="false"
          aria-autocomplete="list"
          aria-haspopup="listbox"
          :aria-expanded="open"
          :aria-controls="open ? `${id}-list` : undefined"
          :aria-activedescendant="open && shown[active] ? `${id}-${active}` : undefined"
          :aria-describedby="hint ? `${id}-hint` : undefined"
          :placeholder="t('firmware.file.boardSearch')"
          class="min-h-hit w-full rounded-sm bg-surface-2 px-3 text-body-sm text-fg shadow-[inset_0_0_0_1px_var(--line)] placeholder:text-fg-subtle disabled:opacity-60"
          data-testid="firmware-board-search"
          @focus="($event.target as HTMLInputElement).select()"
          @click="show"
          @input="onInput"
          @keydown="onKeydown"
          @blur="onBlur"
        />
        <p v-if="hint" :id="`${id}-hint`" class="m-0 text-caption text-fg-muted">{{ hint }}</p>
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
        <div :id="`${id}-list`" role="listbox" :aria-label="t('firmware.file.boardType')">
          <p v-if="shown.length === 0" class="m-0 px-2 py-3 text-body-sm text-fg-muted">
            {{ t('firmware.file.boardNoMatch') }}
          </p>
          <button
            v-for="(board, i) in shown"
            :id="`${id}-${i}`"
            :key="board.platform"
            type="button"
            role="option"
            tabindex="-1"
            :aria-selected="board.platform === value"
            class="flex min-h-hit w-full items-center justify-between gap-3 rounded-sm px-3 text-left text-body-sm"
            :class="i === active ? 'bg-surface-2' : ''"
            data-testid="firmware-board-option"
            @mousedown.prevent
            @mouseenter="active = i"
            @click="pick(board.platform)"
          >
            <span
              class="min-w-0 [overflow-wrap:anywhere]"
              :class="board.platform === value ? 'font-semibold text-accent' : ''"
              >{{ board.platform }}</span
            >
            <span class="shrink-0 text-caption text-fg-muted">{{
              t('firmware.file.boardOption', { id: board.board_id })
            }}</span>
          </button>
          <p v-if="matches.length > shown.length" class="m-0 px-3 py-2 text-caption text-fg-muted">
            {{ t('firmware.file.boardMore', { count: matches.length - shown.length }) }}
          </p>
        </div>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>
