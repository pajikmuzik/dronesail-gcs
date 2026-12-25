//! Telemetry rate requests.
//!
//! ArduPilot keeps message intervals per MAVLink channel (= per link) and
//! forgets them on reboot, so they are requested separately on every link,
//! again whenever a link (re)connects, and again after a reboot. Each message
//! is set with `MAV_CMD_SET_MESSAGE_INTERVAL`, one at a time so ACKs line up.
//! If the vehicle does not support it (or never answers), the legacy
//! `REQUEST_DATA_STREAM(MAV_DATA_STREAM_ALL)` is used instead.
//!
//! Messages that only some pages show ([`group_rates`]: the Sensors pages'
//! IMUs, second GPS, rangefinders and optical flow, the Motors page's servo
//! outputs, the compass calibration) are requested while
//! such a page is open and reset to the vehicle's default rate (interval 0,
//! "reset to default rate" in ArduPilot's `GCS_MAVLINK::set_message_interval`)
//! when it closes, so they cost no link bandwidth during flight. They join
//! the same one-at-a-time queue as the profile, because a `COMMAND_ACK` does
//! not say which message it is for.
//!
//! A reboot shows only in `SYSTEM_TIME`, which is itself one of the requested
//! messages. Behind a radio that stays connected, a vehicle whose own rates
//! (`SRn_*`, `MAVn_*` in newer firmware) are 0 comes back with nothing but heartbeats, so the reboot goes
//! unseen. [`StreamRequester::silent`] therefore names the vehicles whose
//! requested messages stopped, to be asked again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    ATTITUDE_DATA, BATTERY_STATUS_DATA, DISTANCE_SENSOR_DATA, EKF_STATUS_REPORT_DATA,
    GLOBAL_POSITION_INT_DATA, GPS_RAW_INT_DATA, GPS2_RAW_DATA, HOME_POSITION_DATA, MAG_CAL_PROGRESS_DATA,
    MAG_CAL_REPORT_DATA, MISSION_CURRENT_DATA, NAV_CONTROLLER_OUTPUT_DATA, OPTICAL_FLOW_DATA,
    POWER_STATUS_DATA, RAW_IMU_DATA, RC_CHANNELS_DATA, SCALED_IMU2_DATA, SCALED_IMU3_DATA,
    SERVO_OUTPUT_RAW_DATA, SYS_STATUS_DATA, SYSTEM_TIME_DATA, TERRAIN_REPORT_DATA, VFR_HUD_DATA,
    VIBRATION_DATA, WIND_DATA,
};
use gcs_types::{LinkId, StreamGroup, StreamProfile};
use mavlink::MessageData;

/// `(message id, interval in microseconds)`.
pub type StreamRate = (u32, f32);

/// The messages every link asks for.
const PROFILE_MESSAGES: [u32; 16] = [
    ATTITUDE_DATA::ID,
    GLOBAL_POSITION_INT_DATA::ID,
    VFR_HUD_DATA::ID,
    GPS_RAW_INT_DATA::ID,
    SYS_STATUS_DATA::ID,
    EKF_STATUS_REPORT_DATA::ID,
    RC_CHANNELS_DATA::ID,
    SYSTEM_TIME_DATA::ID,
    BATTERY_STATUS_DATA::ID,
    MISSION_CURRENT_DATA::ID,
    HOME_POSITION_DATA::ID,
    NAV_CONTROLLER_OUTPUT_DATA::ID,
    VIBRATION_DATA::ID,
    WIND_DATA::ID,
    TERRAIN_REPORT_DATA::ID,
    POWER_STATUS_DATA::ID,
];

/// The messages and intervals requested for a profile.
///
/// Normal rates have a fast attitude for the HUD (20 Hz, interpolated to the
/// display rate);
/// low-bandwidth rates fit ELRS MAVLink. `TERRAIN_REPORT` is refused by
/// vehicles without terrain support, which simply skips it.
pub fn profile_rates(profile: StreamProfile) -> Vec<StreamRate> {
    let ms = |n: u32| (n * 1000) as f32;
    let set = |rates: [u32; 16]| PROFILE_MESSAGES.into_iter().zip(rates.map(ms)).collect();
    match profile {
        StreamProfile::Normal => set([
            50, 200, 200, 500, 1000, 500, 500, 1000, 1000, 1000, 2000, 500, 1000, 1000, 2000, 2000,
        ]),
        StreamProfile::LowBandwidth => set([
            250, 500, 1000, 2000, 2000, 2000, 2000, 5000, 5000, 2000, 10_000, 2000, 5000, 5000, 10_000,
            10_000,
        ]),
    }
}

/// The sensor messages of the Sensors pages: the three IMUs (with their
/// compasses) and the second GPS. 5 Hz IMUs match the 4 Hz snapshot.
pub fn sensor_rates(profile: StreamProfile) -> Vec<StreamRate> {
    let (imu_ms, gps_ms) = match profile {
        StreamProfile::Normal => (200, 500),
        StreamProfile::LowBandwidth => (1000, 2000),
    };
    let us = |ms: u32| (ms * 1000) as f32;
    vec![
        (RAW_IMU_DATA::ID, us(imu_ms)),
        (SCALED_IMU2_DATA::ID, us(imu_ms)),
        (SCALED_IMU3_DATA::ID, us(imu_ms)),
        (GPS2_RAW_DATA::ID, us(gps_ms)),
    ]
}

/// The servo outputs of the Motors page: 5 Hz matches the 4 Hz snapshot.
pub fn output_rates(profile: StreamProfile) -> Vec<StreamRate> {
    let ms = match profile {
        StreamProfile::Normal => 200,
        StreamProfile::LowBandwidth => 1000,
    };
    vec![(SERVO_OUTPUT_RAW_DATA::ID, (ms * 1000) as f32)]
}

/// Rangefinders and optical flow: 5 Hz matches the 4 Hz snapshot. A vehicle
/// without the sensor accepts the request and sends nothing.
pub fn ranging_rates(profile: StreamProfile) -> Vec<StreamRate> {
    let ms = match profile {
        StreamProfile::Normal => 200,
        StreamProfile::LowBandwidth => 1000,
    };
    vec![
        (DISTANCE_SENSOR_DATA::ID, (ms * 1000) as f32),
        (OPTICAL_FLOW_DATA::ID, (ms * 1000) as f32),
    ]
}

/// Compass calibration: progress while it runs, the result once a second
/// after it (ArduPilot repeats the result until it is saved or cancelled).
pub fn calibration_rates(profile: StreamProfile) -> Vec<StreamRate> {
    let (progress_ms, report_ms) = match profile {
        StreamProfile::Normal => (250, 1000),
        StreamProfile::LowBandwidth => (1000, 2000),
    };
    vec![
        (MAG_CAL_PROGRESS_DATA::ID, (progress_ms * 1000) as f32),
        (MAG_CAL_REPORT_DATA::ID, (report_ms * 1000) as f32),
    ]
}

/// The messages a page group asks for.
pub fn group_rates(group: StreamGroup, profile: StreamProfile) -> Vec<StreamRate> {
    match group {
        StreamGroup::Sensors => sensor_rates(profile),
        StreamGroup::Outputs => output_rates(profile),
        StreamGroup::Ranging => ranging_rates(profile),
        StreamGroup::Calibration => calibration_rates(profile),
    }
}

/// Puts a group's messages back to the vehicle's own rate (its `SRn_*`
/// stream rates, often none) once no page needs them.
pub fn group_reset_rates(group: StreamGroup) -> Vec<StreamRate> {
    group_rates(group, StreamProfile::Normal)
        .into_iter()
        .map(|(id, _)| (id, DEFAULT_RATE_INTERVAL_US))
        .collect()
}

/// `MAV_CMD_SET_MESSAGE_INTERVAL` interval meaning "the default rate".
pub const DEFAULT_RATE_INTERVAL_US: f32 = 0.0;

/// `REQUEST_DATA_STREAM` rate in Hz for the fallback.
pub fn fallback_rate_hz(profile: StreamProfile) -> u16 {
    match profile {
        StreamProfile::Normal => 4,
        StreamProfile::LowBandwidth => 1,
    }
}

/// How one interval request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateResult {
    Accepted,
    /// The vehicle refused this message (e.g. unknown to it); skip it.
    Refused,
    /// The command itself is not supported.
    Unsupported,
    TimedOut,
}

/// What to do next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StreamStep {
    Request(StreamRate),
    /// Switch to `REQUEST_DATA_STREAM`.
    Fallback,
    Done,
}

#[derive(Debug)]
struct Job {
    remaining: VecDeque<StreamRate>,
    /// Message whose request is in flight.
    in_flight: Option<u32>,
    accepted: usize,
    /// Whether a silent or unsupported vehicle sends this link to
    /// `REQUEST_DATA_STREAM`. Only the profile decides that; a queued
    /// sensor request that fails is skipped.
    can_fall_back: bool,
    /// Intervals worked here before, so no answer to the first request means
    /// that the vehicle is still starting: stop, and try again later.
    stop_when_silent: bool,
}

/// No requested message for this long, while the vehicle is heard: ask again.
///
/// A busy vehicle sends less often: `GCS_MAVLINK::get_reschedule_interval_ms`
/// adds up to 2 s to each interval when a radio reports a full buffer, and
/// makes the sum four times longer while parameters, mission requests or FTP
/// replies are sent. The slowest profile's `ATTITUDE` (250 ms) can so take 9 s.
const SILENCE_MIN: Duration = Duration::from_secs(10);
/// Longest pause between two attempts at a vehicle that stays silent.
const SILENCE_MAX: Duration = Duration::from_secs(60);
/// `SYSTEM_TIME` stopped although other messages come (from the vehicle's own
/// rates). A busy vehicle can stretch its longest interval, 5 s, to 28 s.
const CLOCK_SILENCE: Duration = Duration::from_secs(45);

/// When the requested messages of a vehicle last came on a link.
#[derive(Debug)]
struct Heard {
    any: Instant,
    /// `SYSTEM_TIME`; `None` until it came once, as a vehicle may not have it.
    clock: Option<Instant>,
    /// The silence that leads to the next attempt.
    patience: Duration,
    /// A sequence was given up unanswered.
    gave_up: bool,
    /// It was, and then the messages came back by themselves: ask once more,
    /// as rates that a page wanted meanwhile went down with the sequence.
    unfinished: bool,
}

/// Per `(link, vehicle)` request sequences.
#[derive(Debug, Default)]
pub struct StreamRequester {
    jobs: HashMap<(LinkId, u8), Job>,
    heard: HashMap<(LinkId, u8), Heard>,
    /// Links that use `REQUEST_DATA_STREAM`: interval requests are pointless.
    fallen_back: HashSet<(LinkId, u8)>,
    /// Vehicles that accepted an interval on this link.
    intervals_work: HashSet<(LinkId, u8)>,
}

impl StreamRequester {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts (or restarts) the sequence for a vehicle on a link.
    pub fn start(&mut self, link: LinkId, system_id: u8, profile: StreamProfile) -> StreamStep {
        self.start_with(link, system_id, profile_rates(profile))
    }

    /// Starts (or restarts) the sequence with these rates (a profile, maybe
    /// followed by [`sensor_rates`]).
    pub fn start_with(&mut self, link: LinkId, system_id: u8, rates: Vec<StreamRate>) -> StreamStep {
        self.fallen_back.remove(&(link, system_id));
        let mut job = Job {
            remaining: rates.into(),
            in_flight: None,
            accepted: 0,
            can_fall_back: true,
            stop_when_silent: self.intervals_work.contains(&(link, system_id)),
        };
        let step = Self::advance(&mut job);
        self.jobs.insert((link, system_id), job);
        step
    }

    /// The messages of a vehicle are due on this link from now on: it (re)connected or rebooted.
    pub fn expect(&mut self, link: LinkId, system_id: u8, now: Instant) {
        let clock = self
            .heard
            .get(&(link, system_id))
            .and_then(|h| h.clock)
            .map(|_| now);
        let heard = Heard {
            any: now,
            clock,
            patience: SILENCE_MIN,
            gave_up: false,
            unfinished: false,
        };
        self.heard.insert((link, system_id), heard);
    }

    /// Whether this vehicle was already asked on this link ([`Self::expect`]).
    pub fn expects(&self, link: LinkId, system_id: u8) -> bool {
        self.heard.contains_key(&(link, system_id))
    }

    /// Notes a message from the vehicle's autopilot.
    pub fn on_message(&mut self, link: LinkId, system_id: u8, message_id: u32, now: Instant) {
        let Some(heard) = self.heard.get_mut(&(link, system_id)) else {
            return;
        };
        if !PROFILE_MESSAGES.contains(&message_id) {
            return;
        }
        heard.any = now;
        heard.unfinished |= std::mem::take(&mut heard.gave_up);
        if message_id == SYSTEM_TIME_DATA::ID {
            heard.clock = Some(now);
        }
        // While only the clock is missing, the pauses go on growing.
        if message_id == SYSTEM_TIME_DATA::ID || heard.clock.is_none() {
            heard.patience = SILENCE_MIN;
        }
    }

    /// Whether the requested messages stopped, so that they must be requested
    /// again (with [`Self::start_with`]). The caller makes sure that the
    /// vehicle's heartbeats still come. Each `true` makes the next one wait longer, up to [`SILENCE_MAX`].
    pub fn silent(&mut self, link: LinkId, system_id: u8, now: Instant) -> bool {
        let key = (link, system_id);
        if self.jobs.get(&key).is_some_and(|job| job.in_flight.is_some()) {
            return false;
        }
        let Some(heard) = self.heard.get_mut(&key) else {
            return false;
        };
        let since = |t: Instant| now.saturating_duration_since(t);
        let silent = since(heard.any) >= heard.patience
            || heard
                .clock
                .is_some_and(|t| since(t) >= heard.patience.max(CLOCK_SILENCE));
        if silent {
            heard.patience = (heard.patience * 2).min(SILENCE_MAX);
            heard.any = now;
            heard.clock = heard.clock.map(|_| now);
        }
        std::mem::take(&mut heard.unfinished) || silent
    }

    /// Adds rates to the end of the sequence. A request already queued for
    /// the same message is replaced. Returns the first step when the
    /// sequence was idle; `None` when it is busy (the rates follow) or the
    /// link uses `REQUEST_DATA_STREAM`.
    pub fn queue(&mut self, link: LinkId, system_id: u8, rates: Vec<StreamRate>) -> Option<StreamStep> {
        if self.fallen_back.contains(&(link, system_id)) {
            return None;
        }
        match self.jobs.get_mut(&(link, system_id)) {
            Some(job) if job.in_flight.is_some() => {
                for rate in rates {
                    job.remaining.retain(|(id, _)| *id != rate.0);
                    job.remaining.push_back(rate);
                }
                None
            }
            _ => {
                let mut job = Job {
                    remaining: rates.into(),
                    in_flight: None,
                    accepted: 0,
                    can_fall_back: false,
                    stop_when_silent: false,
                };
                let step = Self::advance(&mut job);
                self.jobs.insert((link, system_id), job);
                Some(step)
            }
        }
    }

    fn advance(job: &mut Job) -> StreamStep {
        match job.remaining.pop_front() {
            Some(rate) => {
                job.in_flight = Some(rate.0);
                StreamStep::Request(rate)
            }
            None => {
                job.in_flight = None;
                StreamStep::Done
            }
        }
    }

    /// Feeds back the result of the request for `message_id`. Results for a
    /// sequence that was restarted meanwhile are ignored.
    pub fn on_result(
        &mut self,
        link: LinkId,
        system_id: u8,
        message_id: u32,
        result: RateResult,
    ) -> Option<StreamStep> {
        let job = self.jobs.get_mut(&(link, system_id))?;
        if job.in_flight != Some(message_id) {
            return None;
        }
        if result == RateResult::TimedOut && job.stop_when_silent && job.accepted == 0 {
            if let Some(heard) = self.heard.get_mut(&(link, system_id)) {
                heard.gave_up = true;
            }
            // The next attempt asks for everything wanted then. Only what a
            // closed page no longer wants would be forgotten.
            job.remaining
                .retain(|(_, interval_us)| *interval_us == DEFAULT_RATE_INTERVAL_US);
            return Some(Self::advance(job));
        }
        let fallback = match result {
            RateResult::Accepted => {
                job.accepted += 1;
                self.intervals_work.insert((link, system_id));
                false
            }
            RateResult::Refused => false,
            // Unsupported command, or no answer at all before anything worked.
            RateResult::Unsupported => job.can_fall_back,
            RateResult::TimedOut => job.can_fall_back && job.accepted == 0,
        };
        if fallback {
            self.jobs.remove(&(link, system_id));
            self.fallen_back.insert((link, system_id));
            return Some(StreamStep::Fallback);
        }
        Some(Self::advance(job))
    }

    pub fn forget_link(&mut self, link: LinkId) {
        self.jobs.retain(|(l, _), _| *l != link);
        self.fallen_back.retain(|(l, _)| *l != link);
        self.heard.retain(|(l, _), _| *l != link);
        self.intervals_work.retain(|(l, _)| *l != link);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_through_the_whole_profile() {
        let mut s = StreamRequester::new();
        let rates = profile_rates(StreamProfile::Normal);
        let StreamStep::Request(first) = s.start(1, 1, StreamProfile::Normal) else {
            panic!()
        };
        assert_eq!(first, (ATTITUDE_DATA::ID, 50_000.0));
        let mut current = first.0;
        for expected in &rates[1..] {
            let step = s.on_result(1, 1, current, RateResult::Accepted).unwrap();
            assert_eq!(step, StreamStep::Request(*expected));
            current = expected.0;
        }
        assert_eq!(
            s.on_result(1, 1, current, RateResult::Accepted),
            Some(StreamStep::Done)
        );
    }

    #[test]
    fn skips_a_refused_message() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        let step = s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Refused).unwrap();
        assert!(matches!(step, StreamStep::Request((id, _)) if id == GLOBAL_POSITION_INT_DATA::ID));
    }

    #[test]
    fn falls_back_when_unsupported_or_silent() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        assert_eq!(
            s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Unsupported),
            Some(StreamStep::Fallback)
        );

        s.start(1, 1, StreamProfile::LowBandwidth);
        assert_eq!(
            s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::TimedOut),
            Some(StreamStep::Fallback)
        );
    }

    #[test]
    fn a_late_timeout_after_success_only_skips() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Accepted);
        let step = s
            .on_result(1, 1, GLOBAL_POSITION_INT_DATA::ID, RateResult::TimedOut)
            .unwrap();
        assert!(matches!(step, StreamStep::Request(_)));
    }

    #[test]
    fn queued_sensor_rates_follow_a_running_profile() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        assert_eq!(
            s.queue(1, 1, sensor_rates(StreamProfile::Normal)),
            None,
            "busy: they wait"
        );
        // Closing the page before they went out replaces them.
        assert_eq!(s.queue(1, 1, group_reset_rates(StreamGroup::Sensors)), None);
        let mut current = ATTITUDE_DATA::ID;
        let mut sent = Vec::new();
        while let Some(StreamStep::Request(rate)) = s.on_result(1, 1, current, RateResult::Accepted) {
            sent.push(rate);
            current = rate.0;
        }
        let tail: Vec<_> = sent.iter().rev().take(4).rev().copied().collect();
        assert_eq!(tail, group_reset_rates(StreamGroup::Sensors));
        assert_eq!(sent.len(), profile_rates(StreamProfile::Normal).len() - 1 + 4);
    }

    #[test]
    fn sensor_rates_on_an_idle_link_start_at_once_and_never_fall_back() {
        let mut s = StreamRequester::new();
        assert_eq!(
            s.queue(1, 1, sensor_rates(StreamProfile::LowBandwidth)),
            Some(StreamStep::Request((RAW_IMU_DATA::ID, 1_000_000.0)))
        );
        // A vehicle without SCALED_IMU3 or silence: skip, keep the link as it is.
        let step = s.on_result(1, 1, RAW_IMU_DATA::ID, RateResult::TimedOut).unwrap();
        assert_eq!(step, StreamStep::Request((SCALED_IMU2_DATA::ID, 1_000_000.0)));
        let step = s
            .on_result(1, 1, SCALED_IMU2_DATA::ID, RateResult::Unsupported)
            .unwrap();
        assert!(matches!(step, StreamStep::Request((id, _)) if id == SCALED_IMU3_DATA::ID));
    }

    #[test]
    fn a_link_on_request_data_stream_gets_no_sensor_requests() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Unsupported);
        assert_eq!(s.queue(1, 1, sensor_rates(StreamProfile::Normal)), None);
        // A reconnect tries intervals again.
        assert!(matches!(
            s.start(1, 1, StreamProfile::Normal),
            StreamStep::Request(_)
        ));
        assert!(
            s.queue(1, 1, sensor_rates(StreamProfile::Normal)).is_none(),
            "queued behind the profile"
        );
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// A requester whose first request was answered, with nothing under way.
    fn idle(t0: Instant) -> StreamRequester {
        let mut s = StreamRequester::new();
        s.start_with(1, 1, vec![(ATTITUDE_DATA::ID, 50_000.0)]);
        s.expect(1, 1, t0);
        assert!(!s.silent(1, 1, t0 + secs(30)), "a sequence is under way");
        s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Accepted);
        s
    }

    #[test]
    fn asks_again_when_the_messages_stop_with_growing_pauses() {
        let t0 = Instant::now();
        let mut s = idle(t0);
        s.on_message(1, 1, ATTITUDE_DATA::ID, t0 + secs(2));
        assert!(!s.silent(1, 1, t0 + secs(11)), "9 s is normal on a busy radio");
        // A heartbeat (0) or an answer (77) is no sign of the streams.
        s.on_message(1, 1, 0, t0 + secs(11));
        s.on_message(1, 1, 77, t0 + secs(11));
        let mut at = t0 + secs(2);
        for pause in [10, 20, 40, 60, 60] {
            assert!(!s.silent(1, 1, at + secs(pause - 1)), "{pause}");
            at += secs(pause);
            assert!(s.silent(1, 1, at), "{pause}");
        }
        s.on_message(1, 1, ATTITUDE_DATA::ID, at);
        assert!(
            s.silent(1, 1, at + secs(10)),
            "they came back: patience starts over"
        );
    }

    #[test]
    fn a_stopped_clock_alone_is_enough_once_it_came() {
        let t0 = Instant::now();
        let mut s = idle(t0);
        let attitude = |s: &mut StreamRequester, from: u64, to: u64| {
            (from..to).find(|n| {
                s.on_message(1, 1, ATTITUDE_DATA::ID, t0 + secs(*n));
                s.silent(1, 1, t0 + secs(*n))
            })
        };
        assert_eq!(
            attitude(&mut s, 0, 100),
            None,
            "this vehicle may not have a clock"
        );
        s.on_message(1, 1, SYSTEM_TIME_DATA::ID, t0 + secs(100));
        assert_eq!(attitude(&mut s, 100, 200), Some(145), "28 s is normal");
        let mut from = 145;
        for pause in [45, 45, 60] {
            assert_eq!(attitude(&mut s, from + 1, 500), Some(from + pause));
            from += pause;
        }
    }

    #[test]
    fn a_vehicle_that_is_still_starting_does_not_end_on_request_data_stream() {
        let t0 = Instant::now();
        let mut s = idle(t0);
        s.start(1, 1, StreamProfile::Normal);
        assert_eq!(
            s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::TimedOut),
            Some(StreamStep::Done)
        );
        assert!(s.silent(1, 1, t0 + secs(10)), "the next attempt can come");
        // A page that closes meanwhile still gets its messages reset.
        s.start(1, 1, StreamProfile::Normal);
        assert_eq!(s.queue(1, 1, group_reset_rates(StreamGroup::Outputs)), None);
        assert_eq!(
            s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::TimedOut),
            Some(StreamStep::Request((
                SERVO_OUTPUT_RAW_DATA::ID,
                DEFAULT_RATE_INTERVAL_US
            )))
        );
        assert_eq!(
            s.on_result(1, 1, SERVO_OUTPUT_RAW_DATA::ID, RateResult::TimedOut),
            Some(StreamStep::Done)
        );
        // Where intervals never worked, the legacy request is repeated.
        s.forget_link(1);
        assert!(!s.silent(1, 1, t0 + secs(600)));
        for _ in 0..2 {
            s.start(1, 1, StreamProfile::Normal);
            assert_eq!(
                s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::TimedOut),
                Some(StreamStep::Fallback)
            );
        }
    }

    #[test]
    fn asks_once_more_when_the_messages_return_after_giving_up() {
        let t0 = Instant::now();
        let mut s = idle(t0);
        assert!(s.silent(1, 1, t0 + secs(10)));
        s.start(1, 1, StreamProfile::Normal);
        // A page opens during the attempt, which fails: its rates are lost.
        assert_eq!(s.queue(1, 1, output_rates(StreamProfile::Normal)), None);
        s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::TimedOut);
        assert!(!s.silent(1, 1, t0 + secs(15)));
        // The vehicle had not rebooted: only the radio was bad.
        s.on_message(1, 1, ATTITUDE_DATA::ID, t0 + secs(16));
        assert!(s.silent(1, 1, t0 + secs(16)));
        assert!(!s.silent(1, 1, t0 + secs(17)), "once");
    }

    #[test]
    fn a_reconnect_starts_with_full_patience() {
        let t0 = Instant::now();
        let mut s = idle(t0);
        assert!(s.silent(1, 1, t0 + secs(10)));
        assert!(s.silent(1, 1, t0 + secs(30)));
        s.expect(1, 1, t0 + secs(31));
        assert!(s.silent(1, 1, t0 + secs(41)));
    }

    #[test]
    fn ignores_results_of_an_old_sequence() {
        let mut s = StreamRequester::new();
        s.start(1, 1, StreamProfile::Normal);
        s.on_result(1, 1, ATTITUDE_DATA::ID, RateResult::Accepted);
        s.start(1, 1, StreamProfile::Normal); // reconnected
        assert_eq!(
            s.on_result(1, 1, GLOBAL_POSITION_INT_DATA::ID, RateResult::Accepted),
            None
        );
    }
}
