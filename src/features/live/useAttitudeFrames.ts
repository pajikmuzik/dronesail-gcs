import { onBeforeUnmount, onMounted, watch } from 'vue'
import { attitudeFeed } from './attitudeFeed'
import { RAD_TO_DEG, type AttitudeAngles } from './hudMath'

/** Less than a pixel on the HUD: the sensor noise of a vehicle that stands still. */
const VISIBLE_DEG = 0.1

function looksSame(a: AttitudeAngles, b: AttitudeAngles): boolean {
  const same = (x: number, y: number) => Math.abs(x - y) * RAD_TO_DEG < VISIBLE_DEG
  return same(a.roll, b.roll) && same(a.pitch, b.pitch) && same(a.yaw, b.yaw)
}

/**
 * Calls `draw` in animation frames while the attitude visibly moves, and not at all
 * between: an animation loop that never ends makes the webview draw the whole
 * window 60 times a second, also with no vehicle connected. Nothing is drawn
 * while `paused`; the latest attitude is, right after.
 */
export function useAttitudeFrames(
  draw: (attitude: AttitudeAngles | null) => void,
  paused: () => boolean = () => false,
) {
  let frame: number | null = null
  let stop: (() => void) | null = null
  let drawn: AttitudeAngles | null = null

  function step(now: number) {
    frame = null
    if (paused()) return
    drawn = attitudeFeed.sample(now)
    draw(drawn)
    if (!attitudeFeed.settled(now)) request()
  }

  /** Draws in the next frame, for example after the drawing itself changed. */
  function request() {
    if (!paused()) frame ??= requestAnimationFrame(step)
  }
  watch(paused, request)

  /** Compared with what is on screen, so that a slow turn adds up. */
  function follow() {
    const { latest } = attitudeFeed
    if (!drawn || !latest || !looksSame(drawn, latest)) request()
  }

  onMounted(() => {
    stop = attitudeFeed.onChange(follow)
    request()
  })
  onBeforeUnmount(() => {
    stop?.()
    if (frame !== null) cancelAnimationFrame(frame)
    frame = null
  })

  return { request }
}
