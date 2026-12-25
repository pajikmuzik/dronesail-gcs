import { onBeforeUnmount, ref } from 'vue'

/**
 * Hold-to-confirm for dangerous actions (E-stop, force-arm, flashing).
 *
 * The action fires only after the pointer or the Space/Enter key has been
 * held for `holdMs` without interruption. Releasing early cancels and resets
 * the progress, so a brush or a mis-tap can never trigger it.
 */
export function useHoldToConfirm(holdMs: () => number, onConfirm: () => void) {
  /** 0…1 while holding. */
  const progress = ref(0)
  const holding = ref(false)
  let startedAt = 0
  let frame: number | null = null

  function tick(now: number) {
    if (!holding.value) return
    progress.value = Math.min(1, (now - startedAt) / holdMs())
    if (progress.value >= 1) {
      stop()
      onConfirm()
      return
    }
    frame = requestAnimationFrame(tick)
  }

  function start() {
    if (holding.value) return
    holding.value = true
    startedAt = performance.now()
    progress.value = 0
    frame = requestAnimationFrame(tick)
  }

  function stop() {
    holding.value = false
    progress.value = 0
    if (frame !== null) cancelAnimationFrame(frame)
    frame = null
  }

  function onKeydown(event: KeyboardEvent) {
    if ((event.key === ' ' || event.key === 'Enter') && !event.repeat) {
      event.preventDefault()
      start()
    }
  }

  function onKeyup(event: KeyboardEvent) {
    if (event.key === ' ' || event.key === 'Enter') stop()
  }

  onBeforeUnmount(stop)

  return { progress, holding, start, stop, onKeydown, onKeyup }
}
