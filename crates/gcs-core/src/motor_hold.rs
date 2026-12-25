//! A held motor test: the pilot holds a slider up and the motor spins until
//! it is back at 0 (ADR 0010).
//!
//! ArduPilot has no "spin until told otherwise" (`ArduCopter/motor_test.cpp`):
//! `MAV_CMD_DO_MOTOR_TEST` spins one motor for a timeout. While a test runs,
//! the same command only replaces motor, throttle and timeout, so sending it
//! again and again with a short timeout keeps the motor spinning, and the
//! motor stops by itself when the messages stop. **When no test runs the
//! same command starts one**, so nothing may be sent once the vehicle has
//! ended the test: it disarmed (RC switch, another GCS), or said "finished
//! motor test".
//!
//! **A test writes only its own motor** (`AP_MotorsMatrix::_output_test_seq`);
//! every other motor keeps the output it last had until the test ends (seen
//! in SITL). So several motors spin together when each is sent in turn, and a
//! motor that should stop has to be sent to 0 % (`MOT_PWM_MIN`). The hold
//! tracks what every motor was last sent: motors to stop go first, every
//! change is sent twice, and every 0.25 s one motor is repeated in rotation,
//! even while a slider keeps moving, in case a message was lost. The vehicle must output between two commands,
//! so they never go out closer than [`MIN_SEND_GAP`].
//!
//! This is the state machine of one hold. The core sends what it returns.

use std::time::{Duration, Instant};

/// `param4` of every start and keep-alive: the motor stops this long after
/// the last one that arrived.
pub const TIMEOUT: Duration = Duration::from_millis(1500);
/// How often the test is kept alive: often enough that three lost in a row do
/// not stop the motor. At 0.5 s, two did over ELRS (ADR 0025). The core ticks
/// every 0.1 s, so in practice it is up to 0.3 s.
pub const KEEP_ALIVE_PERIOD: Duration = Duration::from_millis(250);
/// Shortest time between two sends (a slider moved, or the next of several motors).
pub const MIN_SEND_GAP: Duration = Duration::from_millis(100);
/// The page must renew the hold within this time, or the core stops it.
pub const LEASE: Duration = Duration::from_secs(1);
/// A running test shows as armed in the heartbeat (1 Hz) by now; if it does
/// not, it never started.
pub const ARMED_BY: Duration = Duration::from_secs(3);
/// "starting motor test" this soon after the start is the hold's own; later
/// it means the vehicle had ended the test and a keep-alive started it again.
pub const OWN_START_TEXT: Duration = Duration::from_secs(1);
/// Nothing heard from the vehicle for this long: its test may have timed out
/// unseen, and a keep-alive would start it again.
pub const SILENCE: Duration = TIMEOUT;
/// A keep-alive that crossed the vehicle's own end starts a new test within
/// this time.
pub const CROSSING: Duration = Duration::from_secs(2);
/// The motor may run this long after the last test command went out, whether
/// or not a hold is left: [`TIMEOUT`] and the way there on a slow link. So
/// long the pilot's stop is always sent (ADR 0024).
pub const MAY_RUN: Duration = Duration::from_secs(2);

/// STATUSTEXTs of `Copter::motor_test_stop` and `mavlink_motor_test_start`.
pub const TEXT_FINISHED: &str = "finished motor test";
pub const TEXT_STARTING: &str = "starting motor test";

/// What the pilot holds: `count` motors from test-order number `motor`
/// (1 = motor A), all at the same throttle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoldTarget {
    pub motor: u8,
    pub count: u8,
    pub throttle_pct: f32,
}

/// What to do on a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoldStep {
    Wait,
    /// Send the test for this motor at this throttle, with [`TIMEOUT`].
    Send {
        motor: u8,
        throttle_pct: f32,
    },
    /// The page stopped renewing: send the stop and drop the hold.
    Lapsed,
    /// No heartbeat ever showed the test's arm: drop the hold.
    NeverStarted,
    /// The vehicle went silent: drop the hold.
    Silent,
}

/// What one motor of this hold was last sent.
#[derive(Debug, Clone, Copy)]
struct Output {
    motor: u8,
    pct: f32,
    /// Not sent a second time yet.
    unconfirmed: bool,
    /// Order of the sends, so that every motor gets its turn.
    sent_nr: u64,
}

#[derive(Debug, Clone)]
pub struct MotorHold {
    target: HoldTarget,
    started: Instant,
    renewed: Instant,
    sent: Instant,
    /// The last repeat in rotation.
    repeated: Instant,
    /// Every motor of this hold, spinning or stopped again.
    outputs: Vec<Output>,
    sends: u64,
    heard: Instant,
    seen_armed: bool,
}

impl MotorHold {
    /// A hold whose first test, for `target.motor`, goes out now.
    pub fn start(target: HoldTarget, now: Instant) -> Self {
        let mut hold = Self {
            target,
            started: now,
            renewed: now,
            sent: now,
            repeated: now,
            outputs: Vec::new(),
            sends: 1,
            heard: now,
            seen_armed: false,
        };
        hold.add_targets();
        if let Some(first) = hold.outputs.first_mut() {
            first.pct = target.throttle_pct;
            first.unconfirmed = true;
            first.sent_nr = 1;
        }
        hold
    }

    /// The page renewed the hold, perhaps with other motors or throttle.
    pub fn renew(&mut self, target: HoldTarget, now: Instant) {
        self.target = target;
        self.renewed = now;
        self.add_targets();
    }

    /// The vehicle puts every motor to its minimum when a test starts, so
    /// new ones are at 0 %.
    fn add_targets(&mut self) {
        let end = self.target.motor.saturating_add(self.target.count);
        for motor in self.target.motor..end {
            if !self.outputs.iter().any(|o| o.motor == motor) {
                self.outputs.push(Output {
                    motor,
                    pct: 0.0,
                    unconfirmed: false,
                    sent_nr: 0,
                });
            }
        }
    }

    fn wanted(&self, motor: u8) -> f32 {
        let held = motor >= self.target.motor && motor - self.target.motor < self.target.count;
        if held { self.target.throttle_pct } else { 0.0 }
    }

    /// The output to send next, if one is due: motors to stop, then lowered
    /// ones, then the rest. Every [`KEEP_ALIVE_PERIOD`] one send repeats the
    /// motor waiting longest, even while a slider keeps moving, so that a
    /// lost 0 % is always made up for. A 0 % sent only once goes first there
    /// too: no other motor comes up before every 0 % was sent twice.
    fn next(&mut self, now: Instant) -> Option<usize> {
        if now.duration_since(self.sent) < MIN_SEND_GAP {
            return None;
        }
        let oldest = |matches: &dyn Fn(&Output, f32) -> bool| {
            self.outputs
                .iter()
                .enumerate()
                .filter(|(_, o)| matches(o, self.wanted(o.motor)))
                .min_by_key(|(_, o)| o.sent_nr)
                .map(|(i, _)| i)
        };
        if let Some(stop) = oldest(&|o, wanted| wanted == 0.0 && o.pct != 0.0) {
            return Some(stop);
        }
        if now.duration_since(self.repeated) >= KEEP_ALIVE_PERIOD {
            // A motor that never came up needs no 0 %.
            let repeat = oldest(&|o, wanted| wanted == 0.0 && o.unconfirmed)
                .or_else(|| oldest(&|o, wanted| wanted != 0.0 || o.sent_nr > 0));
            self.repeated = now;
            return repeat;
        }
        oldest(&|o, wanted| wanted < o.pct)
            .or_else(|| oldest(&|o, wanted| wanted == 0.0 && o.unconfirmed))
            .or_else(|| oldest(&|o, wanted| wanted != o.pct))
            .or_else(|| oldest(&|o, _| o.unconfirmed))
    }

    /// Call on every tick and right after [`Self::renew`].
    pub fn tick(&mut self, now: Instant) -> HoldStep {
        if now.duration_since(self.renewed) >= LEASE {
            return HoldStep::Lapsed;
        }
        if now.duration_since(self.heard) >= SILENCE {
            return HoldStep::Silent;
        }
        if !self.seen_armed && now.duration_since(self.started) >= ARMED_BY {
            return HoldStep::NeverStarted;
        }
        let Some(i) = self.next(now) else {
            return HoldStep::Wait;
        };
        let motor = self.outputs[i].motor;
        let throttle_pct = self.wanted(motor);
        self.sends += 1;
        self.sent = now;
        self.outputs[i] = Output {
            motor,
            pct: throttle_pct,
            unconfirmed: throttle_pct != self.outputs[i].pct,
            sent_nr: self.sends,
        };
        HoldStep::Send { motor, throttle_pct }
    }

    /// Any message from the vehicle's autopilot.
    pub fn on_heard(&mut self, now: Instant) {
        self.heard = now;
    }

    /// The vehicle said "starting motor test"; `true` when that was not this
    /// hold's own start (with several links it comes once per link).
    #[must_use]
    pub fn restarted(&self, now: Instant) -> bool {
        now.duration_since(self.started) >= OWN_START_TEXT
    }

    /// A heartbeat of the vehicle; `true` when it shows that the vehicle
    /// ended the test (it reported itself armed for it, and no longer does).
    #[must_use]
    pub fn on_heartbeat(&mut self, armed: bool) -> bool {
        self.seen_armed |= armed;
        self.seen_armed && !armed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    const M2: HoldTarget = HoldTarget {
        motor: 2,
        count: 1,
        throttle_pct: 10.0,
    };
    const ALL: HoldTarget = HoldTarget {
        motor: 1,
        count: 4,
        throttle_pct: 10.0,
    };

    /// Ticks every 100 ms from `from` to `to` (ms after `t0`), renewing
    /// each time; returns the sends with their time.
    fn run(hold: &mut MotorHold, target: HoldTarget, t0: Instant, from: u64, to: u64) -> Vec<(u64, u8, f32)> {
        (from..=to)
            .step_by(100)
            .filter_map(|t| {
                hold.on_heard(t0 + ms(t));
                hold.renew(target, t0 + ms(t));
                match hold.tick(t0 + ms(t)) {
                    HoldStep::Send { motor, throttle_pct } => Some((t, motor, throttle_pct)),
                    HoldStep::Wait => None,
                    end => panic!("ended at {t} ms: {end:?}"),
                }
            })
            .collect()
    }

    /// What the motors 1–4 do after these sends.
    fn outputs(sends: &[(u64, u8, f32)]) -> [f32; 4] {
        let mut out = [0.0; 4];
        for &(_, motor, pct) in sends {
            out[usize::from(motor) - 1] = pct;
        }
        out
    }

    #[test]
    fn keeps_the_motor_alive_well_inside_its_timeout() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        assert!(!hold.on_heartbeat(true));
        let sends = run(&mut hold, M2, t0, 100, 5100);
        assert!(sends.iter().all(|s| (s.1, s.2) == (2, 10.0)));
        // Confirmed once, then on every third tick.
        let times: Vec<u64> = sends.iter().map(|s| s.0).collect();
        let expected: Vec<u64> = [100].into_iter().chain((300..=5100).step_by(300)).collect();
        assert_eq!(times, expected);
    }

    /// Longest time between two test commands that arrive, when `lost` in a
    /// row are lost at any point of a held test.
    fn longest_gap(target: HoldTarget, lost: usize) -> u64 {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(target, t0);
        assert!(!hold.on_heartbeat(true));
        let mut times = vec![0];
        times.extend(run(&mut hold, target, t0, 100, 10_000).iter().map(|s| s.0));
        times.windows(lost + 2).map(|w| w[lost + 1] - w[0]).max().unwrap()
    }

    #[test]
    fn three_lost_keep_alives_in_a_row_do_not_stop_the_motor() {
        for target in [M2, ALL] {
            assert!(u128::from(longest_gap(target, 3)) < TIMEOUT.as_millis());
        }
    }

    #[test]
    fn sends_a_new_throttle_at_once_but_not_faster_than_the_gap() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        let harder = HoldTarget {
            throttle_pct: 12.0,
            ..M2
        };
        hold.renew(harder, t0 + ms(40));
        assert_eq!(hold.tick(t0 + ms(40)), HoldStep::Wait);
        assert_eq!(
            hold.tick(t0 + ms(100)),
            HoldStep::Send {
                motor: 2,
                throttle_pct: 12.0
            }
        );
    }

    #[test]
    fn puts_the_motor_before_to_zero_first_and_keeps_doing_so() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        assert!(!hold.on_heartbeat(true));
        let m3 = HoldTarget { motor: 3, ..M2 };
        let sends = run(&mut hold, m3, t0, 200, 2500);
        assert_eq!(
            sends,
            [
                (200, 2, 0.0),
                (300, 2, 0.0),
                (400, 3, 10.0),
                (500, 3, 10.0),
                (600, 2, 0.0),
                (900, 3, 10.0),
                (1200, 2, 0.0),
                (1500, 3, 10.0),
                (1800, 2, 0.0),
                (2100, 3, 10.0),
                (2400, 2, 0.0),
            ]
        );
        // Up again: it is no longer sent to 0 %, the other one is.
        let sends = run(&mut hold, M2, t0, 2600, 5000);
        assert_eq!(sends[..3], [(2600, 3, 0.0), (2700, 3, 0.0), (2800, 2, 10.0)]);
        assert!(sends.iter().all(|&(_, m, pct)| (m == 2) == (pct > 0.0)));
    }

    #[test]
    fn a_second_switch_before_the_first_is_sent_leaves_one_motor_up() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        let to = |motor| HoldTarget { motor, ..M2 };
        // Too soon after the start to send anything: motor 3 never spins.
        hold.renew(to(3), t0 + ms(20));
        assert_eq!(hold.tick(t0 + ms(20)), HoldStep::Wait);
        let sends = run(&mut hold, to(4), t0, 100, 300);
        assert_eq!(sends, [(100, 2, 0.0), (200, 2, 0.0), (300, 4, 10.0)]);
    }

    #[test]
    fn all_motors_spin_together_and_follow_the_throttle() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(ALL, t0);
        assert!(!hold.on_heartbeat(true));
        let sends = run(&mut hold, ALL, t0, 100, 300);
        assert_eq!(sends, [(100, 2, 10.0), (200, 3, 10.0), (300, 4, 10.0)]);
        // Each once more, then in rotation, never one back to 0 %.
        let sends = run(&mut hold, ALL, t0, 400, 4000);
        assert!(sends.iter().all(|s| s.2 == 10.0));
        for motor in 1..=4 {
            assert!(sends.iter().filter(|s| s.1 == motor).count() >= 2);
        }
        let harder = HoldTarget {
            throttle_pct: 15.0,
            ..ALL
        };
        let sends = run(&mut hold, harder, t0, 4100, 4400);
        assert_eq!(outputs(&sends), [15.0; 4]);
        // A slider still moving reaches every motor, not only the first.
        let mut moving = Vec::new();
        for (at, throttle_pct) in [(4500, 16.0), (4600, 17.0), (4700, 18.0), (4800, 19.0)] {
            let target = HoldTarget { throttle_pct, ..ALL };
            moving.extend(run(&mut hold, target, t0, at, at));
        }
        assert_eq!(moving.len(), 4);
        assert!(outputs(&moving).iter().all(|&pct| pct > 15.0));
        // On to one motor: the other three stop before anything else.
        let sends = run(&mut hold, M2, t0, 4900, 5300);
        assert!(sends[..3].iter().all(|s| s.1 != 2 && s.2 == 0.0));
        assert_eq!(outputs(&sends[..3]), [0.0; 4]);
        // The repeat that is due takes one turn, then motor 2 is lowered.
        assert_eq!(sends[3].2, 0.0);
        assert_eq!(sends[4], (5300, 2, 10.0));
    }

    /// Holds `count` motors, then only motor 3 with its slider moving on
    /// every tick, while the first `lost` 0 % messages of every other motor
    /// get lost. Returns how long until the others had all stopped, in ms.
    fn others_stop_after(count: u8, lost: usize) -> u64 {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(HoldTarget { count, ..ALL }, t0);
        assert!(!hold.on_heartbeat(true));
        let mut vehicle = [0.0; 12];
        vehicle[0] = 10.0;
        for (_, motor, pct) in run(&mut hold, HoldTarget { count, ..ALL }, t0, 100, 3000) {
            vehicle[usize::from(motor) - 1] = pct;
        }
        assert_eq!(vehicle.iter().filter(|&&v| v == 10.0).count(), usize::from(count));

        let mut zeros = [0; 12];
        for t in (3100..20_000).step_by(100) {
            let throttle_pct = if (t / 100) % 2 == 0 { 20.0 } else { 21.0 };
            let moving = HoldTarget {
                motor: 3,
                count: 1,
                throttle_pct,
            };
            for (_, motor, pct) in run(&mut hold, moving, t0, t, t) {
                let i = usize::from(motor) - 1;
                if pct == 0.0 {
                    zeros[i] += 1;
                    if zeros[i] <= lost {
                        continue;
                    }
                }
                vehicle[i] = pct;
            }
            if (0..12).all(|i| i == 2 || vehicle[i] == 0.0) {
                return t - 3000;
            }
        }
        panic!("a motor never stopped");
    }

    #[test]
    fn stopped_motors_are_repeated_while_another_slider_keeps_moving() {
        assert!(others_stop_after(4, 0) <= 300);
        assert!(others_stop_after(4, 1) <= 1000);
        assert!(others_stop_after(4, 2) <= 2500);
        // The largest frame, nothing lost and one message each.
        assert!(others_stop_after(12, 0) <= 1100);
        assert!(others_stop_after(12, 1) <= 4000);
    }

    #[test]
    fn a_moving_slider_reaches_all_twelve_motors() {
        let t0 = Instant::now();
        let twelve = HoldTarget { count: 12, ..ALL };
        let mut hold = MotorHold::start(twelve, t0);
        assert!(!hold.on_heartbeat(true));
        let mut last = [0_u64; 12];
        for t in (100_u32..10_000).step_by(100) {
            let throttle_pct = 10.0 + (t / 100 % 2) as f32;
            let at = u64::from(t);
            for (_, motor, pct) in run(
                &mut hold,
                HoldTarget {
                    throttle_pct,
                    ..twelve
                },
                t0,
                at,
                at,
            ) {
                assert!(pct > 0.0);
                last[usize::from(motor) - 1] = at;
            }
            if at > 1500 {
                assert!(last.iter().all(|l| at - l <= 2500), "at {at} ms: {last:?}");
            }
        }
    }

    #[test]
    fn lapses_when_the_page_stops_renewing() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        assert!(!hold.on_heartbeat(true));
        assert!(matches!(hold.tick(t0 + ms(900)), HoldStep::Send { .. }));
        assert_eq!(hold.tick(t0 + ms(1000)), HoldStep::Lapsed);
    }

    #[test]
    fn ends_when_the_vehicle_goes_silent() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        assert!(!hold.on_heartbeat(true));
        hold.renew(M2, t0 + ms(1400));
        assert!(matches!(hold.tick(t0 + ms(1400)), HoldStep::Send { .. }));
        assert_eq!(hold.tick(t0 + ms(1500)), HoldStep::Silent);
    }

    #[test]
    fn a_heartbeat_ends_it_only_after_showing_the_test_armed() {
        let mut hold = MotorHold::start(M2, Instant::now());
        // Sent before the vehicle started the test.
        assert!(!hold.on_heartbeat(false));
        assert!(!hold.on_heartbeat(true));
        assert!(!hold.on_heartbeat(true));
        assert!(hold.on_heartbeat(false));
    }

    #[test]
    fn gives_up_when_no_heartbeat_ever_shows_the_arm() {
        let t0 = Instant::now();
        let mut hold = MotorHold::start(M2, t0);
        run(&mut hold, M2, t0, 100, 2900);
        hold.on_heard(t0 + ms(3000));
        hold.renew(M2, t0 + ms(3000));
        assert_eq!(hold.tick(t0 + ms(3000)), HoldStep::NeverStarted);
    }
}
