<script setup lang="ts">
import { onScopeDispose, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter, type RouteLocationNormalized } from 'vue-router'
import { AppButton, AppDialog } from '@/ui'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useVehicleReboot } from '../shared/useVehicleReboot'
import { useCalibration } from './useCalibration'

/**
 * Asks before the pilot leaves a page whose calibration is not finished:
 * keep it going, or stop it first (the maintainer's choice, ADR 0012). `of` is
 * `null` while there is nothing to ask about.
 */
type Unfinished = 'accel' | 'compass' | 'review'
const props = defineProps<{ of: Unfinished | null }>()
const { t } = useI18n()
const router = useRouter()
const { offline, send } = useCalibration()
const { reboot } = useVehicleReboot()

const open = useVehicleDialog()
/** What the dialog shows; kept while it closes. */
const asked = ref<Unfinished>('compass')
const stopping = ref(false)
const target = shallowRef<RouteLocationNormalized | null>(null)
let allowed = false
const release = router.beforeEach((to, from) => {
  if (allowed || props.of === null || to.path === from.path) return true
  asked.value = props.of
  target.value = to
  open.value = true
  return false
})
onScopeDispose(release)
// Closed in any way (Stay, Esc, another vehicle): the page change is off,
// also for a stop that is still unanswered.
watch(open, (now) => {
  if (!now) target.value = null
})
watch(
  () => props.of,
  (of) => {
    if (of) asked.value = of
    // It ended by itself: stay, so that the pilot sees the result.
    else if (!stopping.value) open.value = false
  },
)

async function leave() {
  const to = target.value
  open.value = false
  if (!to) return
  allowed = true
  await router.push(to)
  // Another guard may have refused: ask again next time.
  allowed = false
}
async function stop() {
  stopping.value = true
  // Refused or unanswered: it still runs, so stay here and let the pilot see that.
  const stopped =
    asked.value === 'accel'
      ? await reboot()
      : await send({ kind: 'cancel_compass_calibration' }, t('sensors.calibration.stop'))
  stopping.value = false
  if (stopped) await leave()
  else open.value = false
}
</script>

<template>
  <AppDialog
    v-model:open="open"
    :title="t(`sensors.calibration.leave.${asked}.title`)"
    :description="t(`sensors.calibration.leave.${asked}.hint`)"
  >
    <p v-if="offline" class="m-0 text-body-sm text-warn">{{ offline }}</p>
    <template #footer>
      <AppButton variant="ghost" data-testid="leave-stay" @click="open = false">{{
        t('sensors.calibration.leave.stay')
      }}</AppButton>
      <AppButton :disabled="offline !== null" :loading="stopping" data-testid="leave-stop" @click="stop">
        {{ t(`sensors.calibration.leave.${asked}.stop`) }}
      </AppButton>
      <AppButton variant="primary" :disabled="stopping" data-testid="leave-keep" @click="leave">{{
        t(`sensors.calibration.leave.${asked}.keep`)
      }}</AppButton>
    </template>
  </AppDialog>
</template>
