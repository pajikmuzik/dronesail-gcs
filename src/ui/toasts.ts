import { defineStore } from 'pinia'
import { ref } from 'vue'

export type ToastTone = 'ok' | 'warn' | 'bad' | 'info'

export interface Toast {
  id: number
  tone: ToastTone
  title: string
  description?: string
  /** A button in the toast; pressing it also closes the toast. */
  action?: { label: string; run: () => void }
}

/** Default lifetimes: errors stay until dismissed, the rest fade. */
const DEFAULT_TIMEOUT_MS: Record<ToastTone, number | null> = { ok: 4000, info: 5000, warn: 8000, bad: null }

/**
 * Toast queue. Every command result and background error ends up here, so no
 * failure is silent.
 */
export const useToastStore = defineStore('toasts', () => {
  const items = ref<Toast[]>([])
  let nextId = 1

  function push(toast: Omit<Toast, 'id'> & { timeoutMs?: number | null }): number {
    const id = nextId++
    items.value.push({
      id,
      tone: toast.tone,
      title: toast.title,
      description: toast.description,
      action: toast.action,
    })
    const timeout = toast.timeoutMs === undefined ? DEFAULT_TIMEOUT_MS[toast.tone] : toast.timeoutMs
    if (timeout !== null) setTimeout(() => dismiss(id), timeout)
    return id
  }

  function dismiss(id: number) {
    items.value = items.value.filter((t) => t.id !== id)
  }

  return { items, push, dismiss }
})
