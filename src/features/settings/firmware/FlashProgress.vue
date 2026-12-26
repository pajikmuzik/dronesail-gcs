<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleAlert, CircleCheck, CircleSlash, TriangleAlert, Usb } from '@lucide/vue'
import { AppButton, ProgressBar } from '@/ui'
import { useFirmwareStore } from '@/stores/firmware'

/** A flash while it runs, and how it ended until the pilot has read it. */
const { t } = useI18n()
const firmware = useFirmwareStore()
const status = computed(() => firmware.status)

const result = computed(() => {
  const s = status.value
  if (s.state === 'done')
    return s.restarted
      ? { icon: CircleCheck, tone: 'text-ok', ...firmware.doneText(s) }
      : { icon: TriangleAlert, tone: 'text-warn', ...firmware.doneText(s) }
  if (s.state === 'cancelled')
    return { icon: CircleSlash, tone: 'text-fg-muted', title: t('firmware.cancelled'), lines: [] }
  if (s.state === 'failed') return { icon: CircleAlert, tone: 'text-bad', ...firmware.failedText(s) }
  return null
})

// The button that started or stopped the flash goes away with it: keep the
// keyboard here instead of at the top of the window.
const root = ref<HTMLElement | null>(null)
watch(
  () => status.value.state,
  async () => {
    await nextTick()
    const at = document.activeElement
    if (!at || at === document.body || at.matches(':disabled')) root.value?.focus()
  },
  { immediate: true },
)

/** How long the message blinks: three times 0.45 s, as in `blink`. */
const BLINK_MS = 1350
const blinking = ref(false)
let blinkTimer: ReturnType<typeof setTimeout> | undefined
onBeforeUnmount(() => clearTimeout(blinkTimer))

/** Someone pressed a control that waits for this message: show them where it is. */
async function remind() {
  clearTimeout(blinkTimer)
  blinking.value = false
  await nextTick()
  const box = root.value
  if (!box) return
  // Reading the size makes the browser start the blinking anew.
  void box.offsetWidth
  blinking.value = true
  blinkTimer = setTimeout(() => (blinking.value = false), BLINK_MS)
  box.querySelector<HTMLElement>('[data-testid="flash-dismiss"]')?.focus({ preventScroll: true })
  box.scrollIntoView({ block: 'nearest' })
}
defineExpose({ remind })
</script>

<template>
  <div
    ref="root"
    tabindex="-1"
    class="-mx-2.5 flex min-h-24 scroll-my-6 flex-col justify-center rounded-sm px-2.5"
    :class="{ blink: blinking }"
    data-testid="flash-progress"
  >
    <div v-if="status.state === 'running'" class="flex flex-col gap-3">
      <div v-if="status.replug" class="flex items-start gap-3" data-testid="flash-replug">
        <Usb class="mt-0.5 size-5 shrink-0 text-accent" aria-hidden="true" />
        <div class="flex flex-col gap-0.5">
          <span class="font-semibold">{{ t('firmware.flash.replug') }}</span>
          <span class="text-body-sm text-fg-muted">{{ t('firmware.flash.replugHint') }}</span>
        </div>
      </div>
      <template v-else>
        <div class="flex items-baseline justify-between gap-4">
          <span class="font-semibold" data-testid="flash-stage">{{
            t(`firmware.stage.${status.stage}`)
          }}</span>
          <span v-if="status.percent !== null" class="text-body-sm text-fg-muted tabular-nums">{{
            t('firmware.flash.percent', { percent: status.percent })
          }}</span>
        </div>
        <ProgressBar :percent="status.percent" :label="t('firmware.flash.progress')" />
      </template>
      <div class="flex min-h-hit items-center justify-between gap-4">
        <span class="text-body-sm text-fg-muted">{{
          status.can_cancel ? t('firmware.flash.stopHint') : t('firmware.flash.keep')
        }}</span>
        <AppButton v-if="status.can_cancel" data-testid="flash-stop" @click="firmware.cancel()">
          {{ t('firmware.flash.stop') }}
        </AppButton>
      </div>
    </div>
    <div v-else-if="result" class="flex items-start gap-3" data-testid="flash-result">
      <component :is="result.icon" class="mt-0.5 size-5 shrink-0" :class="result.tone" aria-hidden="true" />
      <div class="flex min-w-0 flex-1 flex-col gap-1">
        <span class="font-semibold">{{ result.title }}</span>
        <p v-for="line in result.lines" :key="line" class="m-0 text-body-sm text-fg-muted">{{ line }}</p>
      </div>
      <AppButton
        class="shrink-0"
        :variant="blinking ? 'primary' : 'secondary'"
        data-testid="flash-dismiss"
        @click="firmware.dismiss()"
      >
        {{ t('firmware.done.ok') }}
      </AppButton>
    </div>
  </div>
</template>
