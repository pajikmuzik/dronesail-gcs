import { onBeforeUnmount, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { restartDueForGraphics } from '@/services/startApi'
import { useToastStore } from '@/ui'

export const CHECK_EVERY_MS = 60_000

/**
 * With NVIDIA's driver on Linux the page freezes after hours of use (ADR
 * 0034). Says once, in good time, that the app should be started again.
 */
export function useRestartNotice() {
  const { t } = useI18n()
  const toasts = useToastStore()
  let timer: ReturnType<typeof setInterval> | undefined

  async function check() {
    const due = await restartDueForGraphics()
    // `null`: this computer doesn't have the fault.
    if (due !== false) clearInterval(timer)
    if (due) {
      toasts.push({
        tone: 'warn',
        title: t('map.restartTitle'),
        description: t('map.restartDescription'),
        timeoutMs: null,
      })
    }
  }

  onMounted(() => {
    timer = setInterval(() => void check(), CHECK_EVERY_MS)
  })
  onBeforeUnmount(() => clearInterval(timer))
}
