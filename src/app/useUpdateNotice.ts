import { onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { useUpdatesStore } from '@/stores/updates'
import { useToastStore } from '@/ui'

/**
 * Says once that there is a new version (ADR 0035). While a vehicle is armed
 * or busy the notice waits, and one already shown goes away until later.
 */
export function useUpdateNotice() {
  const { t } = useI18n()
  const router = useRouter()
  const updates = useUpdatesStore()
  const toasts = useToastStore()
  let shown: number | null = null
  /** The version the pilot has seen the notice or the page of. */
  let seen: string | null = null

  onMounted(() => void updates.start())

  watch(
    () => [updates.offered, updates.blocker !== null, updates.pageOpen] as const,
    ([version, busy, pageOpen]) => {
      if (version !== null && pageOpen) seen = version
      if (version === null || busy || pageOpen) {
        if (shown === null) return
        // Taken away by us, not by the pilot: it comes back later.
        if (busy && !pageOpen && toasts.items.some((toast) => toast.id === shown)) seen = null
        toasts.dismiss(shown)
        shown = null
      } else if (version !== seen) {
        seen = version
        shown = toasts.push({
          tone: 'info',
          title: t('updates.notice.title', { version }),
          description: t('updates.notice.description'),
          timeoutMs: null,
          action: {
            label: t('updates.notice.show'),
            run: () =>
              void router.push({ name: 'settings', params: { category: 'preferences', tab: 'about' } }),
          },
        })
      }
    },
  )
}
