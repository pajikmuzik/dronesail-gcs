import { onScopeDispose } from 'vue'

/**
 * Runs an async job one at a time; while one runs, further requests wait as
 * one. Keeps a replay from piling up requests, and answers in order.
 */
export function useLatest(job: () => Promise<void>) {
  let running = false
  let again = false
  let stopped = false
  onScopeDispose(() => (stopped = true))

  return async function request() {
    again = true
    if (running) return
    running = true
    try {
      while (again && !stopped) {
        again = false
        await job()
      }
    } finally {
      running = false
    }
  }
}
