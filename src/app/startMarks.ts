import { reportStart } from '@/services/startApi'

/**
 * Start times for the log file: when the page was first on screen and when
 * the map was ready. Sent once, when both are known.
 */
let shownAt: number | null = null
/** `undefined` until the map is ready or has failed. */
let mapAt: number | null | undefined
let sent = false

function send() {
  if (sent || shownAt === null || mapAt === undefined) return
  sent = true
  const unix = (at: number) => performance.timeOrigin + at
  void reportStart(unix(0), unix(shownAt), mapAt === null ? null : unix(mapAt))
}

/** Call right after mounting: the second frame starts when the first is drawn. */
export function markShown() {
  requestAnimationFrame(() =>
    requestAnimationFrame((now) => {
      shownAt = now
      send()
    }),
  )
}

export function markMap(ready: boolean) {
  mapAt ??= ready ? performance.now() : null
  send()
}
