<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Maximize2, Pause, Play, SkipBack, ZoomIn, ZoomOut } from '@lucide/vue'
import { IconButton } from '@/ui'
import { useShortcuts } from '@/app/useShortcuts'
import { useUnits } from '@/composables/useUnits'
import { useLogViewStore } from '@/stores/logView'
import { logStory, positionAt, timeTicks } from './logData'
import { modeText, storyTone, TONE_DOT } from './logStoryText'
import { logTime, type EventTone } from './logText'

/**
 * The whole log at a glance: flight modes, armed time and events, with the
 * part shown in the plots. Dragging moves the replay. The controls sit left
 * and right of the dock.
 */
const { t } = useI18n()
const view = useLogViewStore()
const units = useUnits()

/** Longest step of the replay: after a pause of the page it does not jump. */
const MAX_FRAME_S = 0.25
const ZOOM_FACTOR = 2
/** Room for one time label. */
const TICK_SPACING = 110
/** Slider steps, as parts of the whole log. */
const STEP = 0.01
const PAGE = 0.1

const summary = computed(() => view.log?.summary ?? null)
const percent = (time: number) => (view.duration > 0 ? (time / view.duration) * 100 : 0)

// ---- what the log shows ---------------------------------------------------------

const modes = computed(() =>
  (summary.value?.modes ?? []).map((m, index) => ({
    index,
    text: modeText(m),
    left: percent(m.span.start_s),
    width: percent(m.span.end_s - m.span.start_s),
    current: view.mode === m,
  })),
)
const armed = computed(() =>
  (summary.value?.armed ?? []).map((s) => ({
    left: percent(s.start_s),
    width: percent(s.end_s - s.start_s),
  })),
)
const RANK: Record<EventTone, number> = { neutral: 0, warn: 1, bad: 2 }
/** One mark per spot, the worst one; a boot logs dozens of lines at once. */
const marks = computed(() => {
  const spots = new Map<number, EventTone>()
  for (const entry of summary.value ? logStory(summary.value) : []) {
    if (entry.kind === 'mode') continue
    const spot = Math.round(percent(entry.time_s) * 5) / 5
    const tone = storyTone(entry)
    if (RANK[tone] >= RANK[spots.get(spot) ?? 'neutral']) spots.set(spot, tone)
  }
  return [...spots].map(([left, tone]) => ({ left, tone }))
})

const track = ref<HTMLElement | null>(null)
const width = ref(0)
let observer: ResizeObserver | null = null
const ticks = computed(() => {
  const { times, digits } = timeTicks(
    { start_s: 0, end_s: view.duration },
    Math.max(1, width.value / TICK_SPACING),
  )
  return times.map((time) => ({ left: percent(time), text: logTime(time, digits) }))
})

// ---- moving the replay -----------------------------------------------------------

let scrubbing: number | null = null
function seekTo(event: PointerEvent) {
  const box = track.value?.getBoundingClientRect()
  if (box && box.width > 0) view.seek(((event.clientX - box.left) / box.width) * view.duration)
}
function onDown(event: PointerEvent) {
  if (event.button !== 0 || scrubbing !== null) return
  scrubbing = event.pointerId
  track.value?.setPointerCapture?.(event.pointerId)
  seekTo(event)
}
function onMove(event: PointerEvent) {
  if (scrubbing === event.pointerId) seekTo(event)
}
function onUp(event: PointerEvent) {
  if (scrubbing === event.pointerId) scrubbing = null
}
function onKey(event: KeyboardEvent) {
  const by = (part: number) => view.time + part * view.duration
  const to: Record<string, number> = {
    ArrowLeft: by(-STEP),
    ArrowDown: by(-STEP),
    ArrowRight: by(STEP),
    ArrowUp: by(STEP),
    PageDown: by(-PAGE),
    PageUp: by(PAGE),
    Home: 0,
    End: view.duration,
  }
  const target = to[event.key]
  if (target === undefined) return
  event.preventDefault()
  view.seek(target)
}

let frame: number | null = null
let last = 0
function step(now: number) {
  // Not while the timeline is held; the first frame may be dated before the press.
  if (scrubbing === null) view.advance(Math.min(Math.max(0, now - last) / 1000, MAX_FRAME_S))
  last = now
  frame = view.playing ? requestAnimationFrame(step) : null
}
watch(
  () => view.playing,
  (playing) => {
    if (!playing || frame !== null) return
    last = performance.now()
    frame = requestAnimationFrame(step)
  },
)
useShortcuts({
  ' ': (event) => {
    // On a button, Space presses that button.
    if (event.target instanceof Element && event.target.closest('button, [role="dialog"]')) return
    event.preventDefault()
    view.togglePlay()
  },
})

onMounted(() => {
  const el = track.value
  if (!el) return
  width.value = el.clientWidth
  observer = new ResizeObserver(() => (width.value = el.clientWidth))
  observer.observe(el)
})
onBeforeUnmount(() => {
  observer?.disconnect()
  if (frame !== null) cancelAnimationFrame(frame)
})

// ---- the moment shown -------------------------------------------------------------

const altitude = computed(() =>
  units.altitude(positionAt(summary.value?.track ?? [], view.time)?.alt_rel_m ?? null),
)
const armedText = computed(() =>
  view.armed === null ? '—' : view.armed ? t('logs.replay.armed') : t('logs.replay.disarmed'),
)
</script>

<template>
  <div class="flex flex-col gap-3">
    <section
      class="grid grid-cols-[4rem_minmax(0,1fr)] gap-x-2 rounded-md bg-surface py-3 pr-4 pl-3 shadow-sm"
    >
      <div class="flex flex-col gap-1 text-caption leading-none text-fg-muted">
        <span class="flex h-6 items-center">{{ t('logs.timeline.mode') }}</span>
        <span class="flex h-3 items-center">{{ t('logs.timeline.armed') }}</span>
        <span class="flex h-4 items-center">{{ t('logs.timeline.events') }}</span>
      </div>
      <div
        ref="track"
        class="relative flex cursor-pointer touch-none flex-col gap-1 select-none"
        role="slider"
        tabindex="0"
        :aria-label="t('logs.timeline.label')"
        aria-valuemin="0"
        :aria-valuemax="Math.round(view.duration)"
        :aria-valuenow="Math.round(view.time)"
        :aria-valuetext="
          t('logs.timeline.position', { time: logTime(view.time), total: logTime(view.duration) })
        "
        data-testid="log-timeline"
        @pointerdown="onDown"
        @pointermove="onMove"
        @pointerup="onUp"
        @pointercancel="onUp"
        @keydown="onKey"
      >
        <div class="relative h-6 overflow-hidden rounded-[4px] bg-surface-2">
          <!-- A 1 px gap at the end of each band separates equal tones. -->
          <div
            v-for="mode in modes"
            :key="mode.index"
            class="absolute inset-y-0 border-r border-surface"
            :style="{ left: `${mode.left}%`, width: `${mode.width}%` }"
          >
            <div
              class="flex h-full items-center overflow-hidden px-1.5 text-caption whitespace-nowrap"
              :class="
                mode.current ? 'bg-accent-soft font-semibold text-accent' : 'bg-surface-3 text-fg-muted'
              "
            >
              {{ mode.text }}
            </div>
          </div>
        </div>
        <div class="relative h-3 overflow-hidden rounded-[4px] bg-surface-2">
          <div
            v-for="(span, i) in armed"
            :key="i"
            class="absolute inset-y-0 bg-fg-subtle"
            :style="{ left: `${span.left}%`, width: `${span.width}%` }"
          />
        </div>
        <div class="relative h-4 overflow-hidden rounded-[4px] bg-surface-2">
          <div
            v-for="mark in marks"
            :key="mark.left"
            class="absolute bottom-0 -ml-px w-0.5"
            :class="[TONE_DOT[mark.tone], mark.tone === 'neutral' ? 'h-1/2' : 'z-[1] h-full']"
            :style="{ left: `${mark.left}%` }"
          />
        </div>
        <template v-if="view.zoomed">
          <div
            class="absolute inset-y-0 left-0 bg-surface opacity-60"
            :style="{ width: `${percent(view.view.start_s)}%` }"
          />
          <div
            class="absolute inset-y-0 right-0 bg-surface opacity-60"
            :style="{ width: `${100 - percent(view.view.end_s)}%` }"
          />
        </template>
        <div
          class="pointer-events-none absolute -inset-y-1 z-[2] -ml-px w-0.5 rounded-pill bg-fg"
          :style="{ left: `${percent(view.time)}%` }"
        />
      </div>
      <div class="relative col-start-2 mt-1.5 h-3 text-caption leading-none text-fg-muted" aria-hidden="true">
        <span
          v-for="tick in ticks"
          :key="tick.left"
          class="tabular absolute"
          :class="tick.left < 2 ? '' : tick.left > 97 ? '-translate-x-full' : '-translate-x-1/2'"
          :style="{ left: `${tick.left}%` }"
          >{{ tick.text }}</span
        >
      </div>
    </section>
    <!-- As tall and as far from the edge as the dock, which sits between the two. -->
    <div class="mb-4 flex h-14 items-center justify-between">
      <div class="flex items-center gap-1 rounded-pill bg-surface p-1.5 pr-4 shadow-sm">
        <IconButton :label="t('logs.replay.start')" shape="round" @click="view.seek(0)">
          <SkipBack class="size-5" aria-hidden="true" />
        </IconButton>
        <IconButton
          :label="view.playing ? t('logs.replay.pause') : t('logs.replay.play')"
          shape="round"
          variant="secondary"
          data-testid="log-play"
          @click="view.togglePlay()"
        >
          <Pause v-if="view.playing" class="size-5" aria-hidden="true" />
          <Play v-else class="size-5" aria-hidden="true" />
        </IconButton>
        <button
          type="button"
          class="tabular h-hit w-12 rounded-pill text-body-sm font-medium hover:bg-surface-2"
          :aria-label="t('logs.replay.speed', { speed: view.speed })"
          data-testid="log-speed"
          @click="view.nextSpeed()"
        >
          {{ t('logs.replay.speedShort', { speed: view.speed }) }}
        </button>
        <span class="tabular min-w-30 text-body-sm whitespace-nowrap" data-testid="log-time">
          {{ logTime(view.time, 1) }}
          <span class="text-fg-muted">/ {{ logTime(view.duration) }}</span>
        </span>
      </div>
      <div class="flex items-center gap-1 rounded-pill bg-surface p-1.5 pl-4 shadow-sm">
        <div class="flex w-24 flex-col leading-tight">
          <span class="truncate text-body-sm font-semibold" data-testid="log-mode">
            {{ view.mode ? modeText(view.mode) : '—' }}
          </span>
          <span class="text-caption text-fg-muted" data-testid="log-armed">{{ armedText }}</span>
        </div>
        <div class="flex w-18 flex-col leading-tight">
          <span class="tabular text-body-sm font-semibold whitespace-nowrap" data-testid="log-altitude">
            {{ altitude.text }} {{ altitude.unit }}
          </span>
          <span class="text-caption text-fg-muted">{{ t('logs.replay.altitude') }}</span>
        </div>
        <IconButton
          :label="t('logs.view.zoomOut')"
          shape="round"
          :disabled="!view.zoomed"
          class="disabled:opacity-40"
          @click="view.zoom(ZOOM_FACTOR)"
        >
          <ZoomOut class="size-5" aria-hidden="true" />
        </IconButton>
        <IconButton
          :label="t('logs.view.zoomIn')"
          shape="round"
          data-testid="log-zoom-in"
          @click="view.zoom(1 / ZOOM_FACTOR)"
        >
          <ZoomIn class="size-5" aria-hidden="true" />
        </IconButton>
        <IconButton
          :label="t('logs.view.showAll')"
          shape="round"
          :disabled="!view.zoomed"
          class="disabled:opacity-40"
          data-testid="log-show-all"
          @click="view.showAll()"
        >
          <Maximize2 class="size-5" aria-hidden="true" />
        </IconButton>
      </div>
    </div>
  </div>
</template>
