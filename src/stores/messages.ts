import { defineStore } from 'pinia'
import { computed, shallowRef, triggerRef } from 'vue'
import type { Severity, StatusMessage } from '@/services/gcsApi'

/** Messages kept in the UI (the core keeps the same number). */
const MAX_MESSAGES = 500

/** Severity ranks, most severe first (as `MAV_SEVERITY`). */
export const SEVERITY_RANK: Record<Severity, number> = {
  emergency: 0,
  alert: 1,
  critical: 2,
  error: 3,
  warning: 4,
  notice: 5,
  info: 6,
  debug: 7,
}

/** Wall-clock time of the latest repeat (specta types floats as nullable). */
export const lastAt = (m: StatusMessage) => m.last_unix_ms ?? 0

/**
 * Vehicle messages (`STATUSTEXT`) for the console. The core sends a backlog
 * and then batches of new or updated messages; an update (a repeat) keeps
 * its `seq`, so merging by `seq` is enough.
 */
export const useMessagesStore = defineStore('messages', () => {
  const bySeq = shallowRef(new Map<number, StatusMessage>())

  function ingest(batch: StatusMessage[]) {
    if (batch.length === 0) return
    const map = bySeq.value
    for (const m of batch) map.set(m.seq, m)
    if (map.size > MAX_MESSAGES) {
      const oldest = [...map.values()].sort((a, b) => lastAt(a) - lastAt(b))
      for (const m of oldest.slice(0, map.size - MAX_MESSAGES)) map.delete(m.seq)
    }
    triggerRef(bySeq)
  }

  /** Newest first (a repeat moves to the top). */
  const list = computed(() => [...bySeq.value.values()].sort((a, b) => lastAt(b) - lastAt(a)))

  /** Warnings and worse from one vehicle since a time (for command toasts). */
  function problemsSince(systemId: number, sinceUnixMs: number): StatusMessage[] {
    return list.value.filter(
      (m) =>
        m.system_id === systemId &&
        lastAt(m) >= sinceUnixMs &&
        SEVERITY_RANK[m.severity] <= SEVERITY_RANK.warning,
    )
  }

  function clear() {
    bySeq.value = new Map()
  }

  return { list, ingest, problemsSince, clear }
})
