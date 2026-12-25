/**
 * Limits and timing of the held motor test (ADR 0010), matching the core
 * (`gcs-core::actions`, `gcs-core::motor_hold`).
 */

/** Highest throttle, in percent of `MOT_PWM_MIN`…`MOT_PWM_MAX` (`MOTOR_TEST_MAX_THROTTLE_PCT`). */
export const MAX_THROTTLE_PCT = 100
/** Above this the page warns that the motor pulls hard (maintainer's choice, M4.R4). */
export const THROTTLE_WARN_PCT = 20
/** How often the page looks for a moved slider or a due renewal. */
export const HOLD_TICK_MS = 100
/** How often the page renews the hold; the core stops it after 1 s without (`LEASE`). */
export const HOLD_RENEW_MS = 300
/**
 * After a stop the vehicle reports itself armed until its next heartbeat
 * (1 Hz). If none ever showed it armed, one may still come within this time.
 * Longer than the test's 1.5 s timeout: a start before that would leave the
 * motor before spinning if the stop was lost.
 */
export const HEARTBEAT_WAIT_MS = 1700
/** Armed for longer than this after a stop is not the test's doing. */
export const DISARM_WAIT_MS = 3000

/** Motors held up: `count` from test-order number `motor` (1 = A), all together. */
export interface MotorTarget {
  motor: number
  count: number
}
