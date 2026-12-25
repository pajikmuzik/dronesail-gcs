import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { vehicleAction } from '@/services/gcsApi'
import { useFlightStore } from '@/stores/flight'
import { useGcsStore } from '@/stores/gcs'
import { DISARM_WAIT_MS, HEARTBEAT_WAIT_MS, HOLD_RENEW_MS, HOLD_TICK_MS, type MotorTarget } from './motorTest'

/**
 * A held motor test (ADR 0010): `hold` starts it or moves it to another
 * motor or throttle, and it runs until `stop`. The core keeps the vehicle's
 * test alive only while this renews it, so a closed page or a frozen window
 * stops the motor, and refuses it unless the app is in front (ADR 0033). A renewal never starts a test: once the
 * vehicle or the core has ended it, everything here goes back to 0.
 */
export function useMotorHold() {
  const { t } = useI18n()
  const flight = useFlightStore()
  const gcs = useGcsStore()

  const held = ref<(MotorTarget & { systemId: number; pct: number }) | null>(null)
  /** Stopped, but the vehicle may still report the test's arm. */
  const settling = ref(false)
  /**
   * Why the last hold ended without the pilot: the app was not the window in front (ADR 0033), or
   * anything else the vehicle or the core ended it for.
   */
  const ended = ref<'left_front' | 'other' | null>(null)

  /** Replies to an earlier hold must not touch this one. */
  let session = 0
  /** The vehicle of the last hold. */
  const lastSystemId = ref<number | null>(null)
  /** Whether that vehicle reports itself armed; another one may be active by now. */
  const armed = () => gcs.vehicles.find((v) => v.system_id === lastSystemId.value)?.armed
  let accepted = false
  let renewing = false
  let sent = ''
  let sentAt = 0
  let timer: ReturnType<typeof setInterval> | undefined
  let settleTimer: ReturnType<typeof setTimeout> | undefined

  const values = (h: MotorTarget & { pct: number }) => ({
    motor: h.motor,
    count: h.count,
    throttle_pct: h.pct,
  })

  function settled() {
    clearTimeout(settleTimer)
    settling.value = false
  }
  /** The hold is over here; the vehicle still has to show it. */
  function release() {
    session += 1
    held.value = null
    clearInterval(timer)
    clearTimeout(settleTimer)
    settling.value = true
    settleTimer = setTimeout(
      () => {
        if (!armed()) return settled()
        settleTimer = setTimeout(settled, DISARM_WAIT_MS - HEARTBEAT_WAIT_MS)
      },
      armed() ? DISARM_WAIT_MS : HEARTBEAT_WAIT_MS,
    )
  }
  watch(armed, (isArmed) => {
    if (isArmed === false && settling.value) settled()
  })

  async function renew() {
    const h = held.value
    if (!h || renewing) return
    const key = JSON.stringify(values(h))
    if (key === sent && Date.now() - sentAt < HOLD_RENEW_MS) return
    sent = key
    sentAt = Date.now()
    renewing = true
    const mine = session
    let running = false
    let leftFront = false
    try {
      const result = await vehicleAction({
        system_id: h.systemId,
        action: { kind: 'motor_test_update', ...values(h) },
      })
      running = result.outcome === 'accepted'
      leftFront = result.outcome === 'unavailable' && result.reason === 'not_in_front'
    } catch (error) {
      console.error('motor test', error)
    } finally {
      renewing = false
    }
    if (running || mine !== session) return
    // A refused start says so itself (its toast).
    ended.value = accepted ? (leftFront ? 'left_front' : 'other') : null
    release()
  }

  async function start(systemId: number, target: MotorTarget, pct: number) {
    session += 1
    const mine = session
    accepted = false
    ended.value = null
    held.value = { ...target, systemId, pct }
    lastSystemId.value = systemId
    sent = JSON.stringify(values(held.value))
    sentAt = Date.now()
    clearInterval(timer)
    timer = setInterval(() => void renew(), HOLD_TICK_MS)
    const ok = await flight.run(
      systemId,
      { kind: 'motor_test_hold', ...values(held.value) },
      t('fc.motors.test.action'),
      { quietAccept: true },
    )
    if (mine !== session) return
    accepted = ok
    if (!ok) release()
  }

  /** Spins `target` at `pct`; 0 stops it. Other motors stop. */
  function hold(systemId: number, target: MotorTarget, pct: number) {
    const h = held.value
    if (pct <= 0) {
      if (h && h.motor === target.motor && h.count === target.count) stop()
      return
    }
    if (h) held.value = { ...target, systemId: h.systemId, pct }
    else if (!settling.value) void start(systemId, target, pct)
  }

  function sendStop(systemId: number) {
    // No toast: without a link the vehicle stops on its own within 1.5 s.
    vehicleAction({ system_id: systemId, action: { kind: 'motor_test_stop' } }).catch((error: unknown) =>
      console.error('stop motor test', error),
    )
  }
  function stop() {
    const h = held.value
    if (!h) return
    release()
    sendStop(h.systemId)
  }
  /**
   * The pilot's own Stop, or the page going away. While settling the motor may still run (a lost
   * stop, or a hold that ended unanswered), so it is sent again (ADR 0024).
   */
  function pressStop() {
    if (held.value) stop()
    else if (settling.value && lastSystemId.value !== null) sendStop(lastSystemId.value)
  }

  const onVisibility = () => {
    if (!document.hidden) return
    if (held.value) ended.value = 'left_front'
    pressStop()
  }
  document.addEventListener('visibilitychange', onVisibility)
  onBeforeUnmount(() => {
    document.removeEventListener('visibilitychange', onVisibility)
    pressStop()
    clearTimeout(settleTimer)
  })

  return { held: computed(() => held.value), settling, ended, hold, stop, pressStop }
}
