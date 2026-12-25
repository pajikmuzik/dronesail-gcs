//! Accelerometer and compass calibration, followed from the vehicle's own
//! messages (ADR 0012). Pure state machines: the core sends the commands
//! (see [`crate::actions`]) and feeds what comes back.
//!
//! Checked against ArduPilot master d0846bf (2026-12-11).
//!
//! **Accelerometer** (`AP_AccelCal`): the vehicle leads. After the start it
//! repeats a `COMMAND_LONG` `MAV_CMD_ACCELCAL_VEHICLE_POS` every second with
//! the pose it waits for (1–6) in `param1`, on the link that started it. The
//! GCS answers with the same command once the vehicle lies that way. At the
//! end it repeats 16777215 (success) or 16777216 (failed) until a reboot or a
//! new start. There is no command to cancel it: only arming ends it (text
//! "Calibration cancelled"), otherwise a reboot.
//!
//! **Compass** (`AP_Compass_Calibration.cpp`): every calibrating compass
//! sends `MAG_CAL_PROGRESS` while it collects samples, then `MAG_CAL_REPORT`
//! again and again until it is accepted or cancelled. `cal_mask` names the
//! compasses taking part. Once accepted or cancelled the vehicle says nothing
//! more, so those two ends come from the answers to our commands.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gcs_proto::dialect::{MAG_CAL_PROGRESS_DATA, MAG_CAL_REPORT_DATA, MagCalStatus};
use gcs_types::{
    AccelCalibration, AccelPose, AccelStage, CompassCalResult, CompassCalState, CompassCalStatus,
    CompassCalibration, CompassStage, VehicleCalibration,
};

use crate::stats::millis;

/// `ACCELCAL_VEHICLE_POS_SUCCESS` and `_FAILED`, as sent in `param1`.
const ACCELCAL_SUCCESS: f32 = 16_777_215.0;
const ACCELCAL_FAILED: f32 = 16_777_216.0;
/// `AP_AccelCal::cancel`: arming ended the calibration.
const TEXT_CANCELLED: &str = "Calibration cancelled";

/// ArduPilot measures one pose for 0.5 s and gives up after 1.5 s. Asked for
/// the same pose again later than this, it never started measuring.
const SAMPLE_TIME: Duration = Duration::from_secs(2);
/// Messages this soon after a save or cancel were already on their way.
const CROSSING: Duration = Duration::from_secs(3);
/// The vehicle repeats itself at least every 2 s. After this long without a
/// word, a running calibration no longer blocks a new one.
const SILENCE: Duration = Duration::from_secs(10);
/// The vehicle repeats its compass results every 1–2 s until they are saved
/// or dropped. Older ones may be gone (dropped by another ground station, or
/// by a reboot the link did not show), and ArduPilot answers a save of
/// nothing with "accepted" (`Compass::_accept_calibration_mask`).
const RESULTS_FRESH: Duration = Duration::from_secs(5);

const POSES: [AccelPose; 6] = [
    AccelPose::Level,
    AccelPose::LeftSide,
    AccelPose::RightSide,
    AccelPose::NoseDown,
    AccelPose::NoseUp,
    AccelPose::Back,
];

/// `ACCELCAL_VEHICLE_POS` number of a pose.
pub fn pose_number(pose: AccelPose) -> f32 {
    match pose {
        AccelPose::Level => 1.0,
        AccelPose::LeftSide => 2.0,
        AccelPose::RightSide => 3.0,
        AccelPose::NoseDown => 4.0,
        AccelPose::NoseUp => 5.0,
        AccelPose::Back => 6.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Accel {
    /// `accepted`: the vehicle answered the start. Until then the results it
    /// still repeats belong to the calibration before.
    Starting {
        accepted: bool,
    },
    Waiting(AccelPose),
    Sampling {
        pose: AccelPose,
        since: Instant,
    },
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompassEnd {
    Saved,
    Cancelled,
}

#[derive(Debug)]
struct Compass {
    /// By compass index; only those of the vehicle's last `cal_mask`.
    list: BTreeMap<u8, CompassCalStatus>,
    cal_mask: u8,
    end: Option<(CompassEnd, Instant)>,
    heard: Instant,
}

impl Compass {
    fn new(now: Instant) -> Self {
        Self {
            list: BTreeMap::new(),
            cal_mask: 0,
            end: None,
            heard: now,
        }
    }

    fn stage(&self) -> CompassStage {
        match self.end {
            Some((CompassEnd::Saved, _)) => return CompassStage::Saved,
            Some((CompassEnd::Cancelled, _)) => return CompassStage::Cancelled,
            None => {}
        }
        // Every compass of the mask has to be done, also one not heard yet.
        let done = |i: u8| self.list.get(&i).is_some_and(|c| c.result.is_some());
        if self.cal_mask == 0 || !bits(self.cal_mask).all(done) {
            CompassStage::Running
        } else if self.good_mask() != 0 {
            CompassStage::Review
        } else {
            CompassStage::Failed
        }
    }

    /// The compasses that succeeded.
    fn good_mask(&self) -> u8 {
        self.list
            .values()
            .filter(|c| c.state == CompassCalState::Succeeded)
            .fold(0, |mask, c| mask | bit(c.index))
    }
}

fn bit(index: u8) -> u8 {
    1u8.checked_shl(u32::from(index)).unwrap_or(0)
}

fn bits(mask: u8) -> impl Iterator<Item = u8> {
    (0..8).filter(move |&i| mask & bit(i) != 0)
}

/// Which compasses a save stores, and which failed ones it drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompassSave {
    pub good_mask: u8,
    pub failed_mask: u8,
}

/// The calibrations of one vehicle.
#[derive(Debug, Default)]
pub struct Calibration {
    accel: Option<(Accel, Instant)>,
    compass: Option<Compass>,
}

impl Calibration {
    // ---- accelerometer ---------------------------------------------------

    /// The start command goes out.
    pub fn accel_start(&mut self, now: Instant) {
        self.accel = Some((Accel::Starting { accepted: false }, now));
    }

    /// The vehicle accepted the start.
    pub fn accel_accepted(&mut self, now: Instant) {
        if let Some((Accel::Starting { accepted }, heard)) = &mut self.accel {
            *accepted = true;
            *heard = now;
        }
    }

    /// The start was refused or stayed unanswered. If it did start, the
    /// vehicle's first request brings the calibration back.
    pub fn accel_not_started(&mut self) {
        if matches!(self.accel, Some((Accel::Starting { .. }, _))) {
            self.accel = None;
        }
    }

    /// The vehicle took the pilot's "in position".
    pub fn accel_pose_accepted(&mut self, pose: AccelPose, now: Instant) {
        if self.waiting_pose() == Some(pose) {
            self.accel = Some((Accel::Sampling { pose, since: now }, now));
        }
    }

    /// `MAV_CMD_ACCELCAL_VEHICLE_POS` from the vehicle.
    pub fn on_accel_position(&mut self, param1: f32, now: Instant) {
        let current = self.accel.map(|(state, _)| state);
        let starting = matches!(current, Some(Accel::Starting { accepted: false }));
        let next = if param1 == ACCELCAL_SUCCESS || param1 == ACCELCAL_FAILED {
            if starting {
                return;
            }
            if param1 == ACCELCAL_SUCCESS {
                Accel::Succeeded
            } else {
                Accel::Failed
            }
        } else if let Some(pose) = POSES.into_iter().find(|p| pose_number(*p) == param1) {
            match current {
                // A request that crossed our answer.
                Some(Accel::Sampling { pose: p, since }) if p == pose && now < since + SAMPLE_TIME => {
                    Accel::Sampling { pose, since }
                }
                _ => Accel::Waiting(pose),
            }
        } else {
            return;
        };
        self.accel = Some((next, now));
    }

    pub fn on_text(&mut self, text: &str, now: Instant) {
        if text == TEXT_CANCELLED && self.accel_running() {
            self.accel = Some((Accel::Cancelled, now));
        }
    }

    /// The pose the vehicle waits for.
    pub fn waiting_pose(&self) -> Option<AccelPose> {
        match self.accel {
            Some((Accel::Waiting(pose), _)) => Some(pose),
            _ => None,
        }
    }

    fn accel_running(&self) -> bool {
        matches!(
            self.accel,
            Some((
                Accel::Starting { .. } | Accel::Waiting(_) | Accel::Sampling { .. },
                _
            ))
        )
    }

    // ---- compass ---------------------------------------------------------

    /// The vehicle accepted the start: forget the calibration before.
    pub fn compass_started(&mut self, now: Instant) {
        self.compass = Some(Compass::new(now));
    }

    pub fn compass_saved(&mut self, now: Instant) {
        if let Some(c) = &mut self.compass {
            c.end = Some((CompassEnd::Saved, now));
        }
    }

    pub fn compass_cancelled(&mut self, now: Instant) {
        if let Some(c) = &mut self.compass {
            c.end = Some((CompassEnd::Cancelled, now));
        }
    }

    pub fn on_mag_cal_progress(&mut self, m: &MAG_CAL_PROGRESS_DATA, now: Instant) {
        let state = match m.cal_status {
            MagCalStatus::MAG_CAL_WAITING_TO_START => CompassCalState::Waiting,
            MagCalStatus::MAG_CAL_RUNNING_STEP_ONE | MagCalStatus::MAG_CAL_RUNNING_STEP_TWO => {
                CompassCalState::Running
            }
            _ => return,
        };
        let status = CompassCalStatus {
            index: m.compass_id,
            state,
            completion_pct: m.completion_pct.min(100),
            result: None,
        };
        self.on_compass(status, m.cal_mask, false, now);
    }

    pub fn on_mag_cal_report(&mut self, m: &MAG_CAL_REPORT_DATA, now: Instant) {
        let state = match m.cal_status {
            MagCalStatus::MAG_CAL_SUCCESS => CompassCalState::Succeeded,
            MagCalStatus::MAG_CAL_FAILED => CompassCalState::Failed,
            MagCalStatus::MAG_CAL_FAILED_ORIENTATION => CompassCalState::BadOrientation,
            MagCalStatus::MAG_CAL_FAILED_RADIUS => CompassCalState::BadRadius,
            MagCalStatus::MAG_CAL_FAILED_OFFSETS => CompassCalState::BadOffsets,
            MagCalStatus::MAG_CAL_FAILED_DIAG_SCALING => CompassCalState::BadScaling,
            MagCalStatus::MAG_CAL_FAILED_RESIDUALS_HIGH => CompassCalState::BadFit,
            _ => return,
        };
        let status = CompassCalStatus {
            index: m.compass_id,
            state,
            completion_pct: 100,
            result: Some(CompassCalResult {
                fitness_mgauss: m.fitness,
                offsets_mgauss: [m.ofs_x, m.ofs_y, m.ofs_z],
                old_orientation: m.old_orientation as u8,
                new_orientation: m.new_orientation as u8,
            }),
        };
        // Set when another ground station started it with autosave.
        self.on_compass(status, m.cal_mask, m.autosaved != 0, now);
    }

    fn on_compass(&mut self, status: CompassCalStatus, cal_mask: u8, saved: bool, now: Instant) {
        if let Some((_, at)) = self.compass.as_ref().and_then(|c| c.end)
            && now < at + CROSSING
        {
            return;
        }
        let c = self.compass.get_or_insert_with(|| Compass::new(now));
        if c.end.is_some() && !saved {
            // A failed compass nobody dropped repeats its result for ever.
            if status.result.is_some() && c.list.get(&status.index) == Some(&status) {
                return;
            }
            *c = Compass::new(now); // a new one, started elsewhere
        }
        c.cal_mask = cal_mask;
        c.list.insert(status.index, status);
        c.list.retain(|&i, _| cal_mask & bit(i) != 0);
        c.heard = now;
        if saved && c.end.is_none() && c.stage() == CompassStage::Review {
            c.end = Some((CompassEnd::Saved, now));
        }
    }

    /// What a save would store; `None` when there is nothing to save, or the
    /// vehicle no longer says it has the results.
    pub fn compass_save(&self, now: Instant) -> Option<CompassSave> {
        let c = self.compass.as_ref()?;
        (c.stage() == CompassStage::Review && now < c.heard + RESULTS_FRESH).then(|| CompassSave {
            good_mask: c.good_mask(),
            failed_mask: c.cal_mask & !c.good_mask(),
        })
    }

    pub fn compass_running(&self) -> bool {
        self.compass
            .as_ref()
            .is_some_and(|c| c.stage() == CompassStage::Running)
    }

    /// Whether its messages are still needed: until the results are saved
    /// or dropped.
    pub fn compass_unfinished(&self) -> bool {
        self.compass
            .as_ref()
            .is_some_and(|c| matches!(c.stage(), CompassStage::Running | CompassStage::Review))
    }

    // ---- both ------------------------------------------------------------

    /// Whether a calibration runs that a new one must not disturb.
    pub fn busy(&self, now: Instant) -> bool {
        let recent = |heard: Instant| now < heard + SILENCE;
        // An unanswered start ends with its command, not with silence. An
        // accepted one may stay silent: `AP_AccelCal::start` also accepts
        // while one runs, whose requests go to the link that started it.
        let starting = matches!(self.accel, Some((Accel::Starting { accepted: false }, _)));
        starting
            || (self.accel_running() && self.accel.is_some_and(|(_, heard)| recent(heard)))
            || (self.compass_running() && self.compass.as_ref().is_some_and(|c| recent(c.heard)))
    }

    pub fn snapshot(&self, now: Instant) -> VehicleCalibration {
        let age = |heard: Instant| millis(now.saturating_duration_since(heard));
        VehicleCalibration {
            accel: self.accel.map(|(state, heard)| {
                let (stage, pose) = match state {
                    Accel::Starting { .. } => (AccelStage::Starting, None),
                    Accel::Waiting(pose) => (AccelStage::Waiting, Some(pose)),
                    Accel::Sampling { pose, .. } => (AccelStage::Sampling, Some(pose)),
                    Accel::Succeeded => (AccelStage::Succeeded, None),
                    Accel::Failed => (AccelStage::Failed, None),
                    Accel::Cancelled => (AccelStage::Cancelled, None),
                };
                AccelCalibration {
                    stage,
                    pose,
                    age_ms: age(heard),
                }
            }),
            compass: self.compass.as_ref().map(|c| CompassCalibration {
                stage: c.stage(),
                compasses: c.list.values().copied().collect(),
                age_ms: age(c.heard),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn accel(c: &Calibration, now: Instant) -> (AccelStage, Option<AccelPose>) {
        let a = c.snapshot(now).accel.unwrap();
        (a.stage, a.pose)
    }

    fn stage(c: &Calibration, now: Instant) -> CompassStage {
        c.snapshot(now).compass.unwrap().stage
    }

    fn progress(compass_id: u8, completion_pct: u8) -> MAG_CAL_PROGRESS_DATA {
        MAG_CAL_PROGRESS_DATA {
            compass_id,
            cal_mask: 0b11,
            cal_status: MagCalStatus::MAG_CAL_RUNNING_STEP_ONE,
            completion_pct,
            ..Default::default()
        }
    }

    fn report(compass_id: u8, cal_status: MagCalStatus) -> MAG_CAL_REPORT_DATA {
        MAG_CAL_REPORT_DATA {
            compass_id,
            cal_mask: 0b11,
            cal_status,
            fitness: 4.5,
            ofs_x: 10.0,
            ofs_y: -20.0,
            ofs_z: 30.0,
            ..Default::default()
        }
    }

    #[test]
    fn accel_goes_through_the_poses_to_success() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.accel_start(t);
        c.accel_accepted(t);
        assert_eq!(accel(&c, t), (AccelStage::Starting, None));
        let mut now = t;
        for pose in POSES {
            now += S;
            c.on_accel_position(pose_number(pose), now);
            assert_eq!(accel(&c, now), (AccelStage::Waiting, Some(pose)));
            c.accel_pose_accepted(pose, now);
            assert_eq!(accel(&c, now), (AccelStage::Sampling, Some(pose)));
            assert!(c.busy(now));
        }
        c.on_accel_position(ACCELCAL_SUCCESS, now + S);
        assert_eq!(accel(&c, now + S), (AccelStage::Succeeded, None));
        assert!(!c.busy(now + S));
    }

    #[test]
    fn accel_ignores_the_last_result_until_the_new_start_is_accepted() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_accel_position(ACCELCAL_FAILED, t);
        assert_eq!(accel(&c, t).0, AccelStage::Failed, "seen after an app restart");
        c.accel_start(t);
        c.on_accel_position(ACCELCAL_FAILED, t);
        assert_eq!(accel(&c, t).0, AccelStage::Starting);
        c.accel_accepted(t);
        c.on_accel_position(ACCELCAL_FAILED, t + S);
        assert_eq!(accel(&c, t + S).0, AccelStage::Failed);
    }

    #[test]
    fn a_request_that_crossed_the_answer_does_not_end_sampling() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_accel_position(1.0, t);
        c.accel_pose_accepted(AccelPose::Level, t);
        c.on_accel_position(1.0, t + Duration::from_millis(50));
        assert_eq!(accel(&c, t).0, AccelStage::Sampling);
        // Still asking after the longest measurement: it never began.
        c.on_accel_position(1.0, t + SAMPLE_TIME);
        assert_eq!(accel(&c, t).0, AccelStage::Waiting);
    }

    #[test]
    fn accel_pose_answer_for_another_pose_changes_nothing() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_accel_position(2.0, t);
        c.accel_pose_accepted(AccelPose::Level, t);
        assert_eq!(accel(&c, t), (AccelStage::Waiting, Some(AccelPose::LeftSide)));
        c.on_accel_position(99.0, t);
        assert_eq!(accel(&c, t), (AccelStage::Waiting, Some(AccelPose::LeftSide)));
    }

    #[test]
    fn arming_cancels_only_a_running_accel_calibration() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_text(TEXT_CANCELLED, t);
        assert_eq!(c.snapshot(t).accel, None);
        c.on_accel_position(3.0, t);
        c.on_text(TEXT_CANCELLED, t);
        assert_eq!(accel(&c, t).0, AccelStage::Cancelled);
    }

    #[test]
    fn a_refused_start_leaves_nothing_and_a_silent_one_can_come_back() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.accel_start(t);
        assert!(c.busy(t + 20 * S), "the start is still unanswered");
        c.accel_not_started();
        assert_eq!(c.snapshot(t).accel, None);
        c.on_accel_position(1.0, t);
        assert_eq!(accel(&c, t).0, AccelStage::Waiting);
        assert!(!c.busy(t + SILENCE), "the vehicle went quiet");
    }

    #[test]
    fn an_accepted_start_without_a_request_does_not_block_for_ever() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.accel_start(t);
        c.accel_accepted(t + 20 * S);
        assert!(c.busy(t + 29 * S));
        assert!(!c.busy(t + 30 * S));
    }

    #[test]
    fn results_the_vehicle_no_longer_repeats_cannot_be_saved() {
        let t = Instant::now();
        let mut c = Calibration::default();
        for i in 0..2 {
            c.on_mag_cal_report(&report(i, MagCalStatus::MAG_CAL_SUCCESS), t);
        }
        assert!(c.compass_save(t + 4 * S).is_some());
        assert_eq!(c.compass_save(t + RESULTS_FRESH), None);
        assert!(c.compass_unfinished());
        c.on_mag_cal_report(&report(0, MagCalStatus::MAG_CAL_SUCCESS), t + 6 * S);
        assert!(c.compass_save(t + 7 * S).is_some());
    }

    #[test]
    fn a_failed_compass_left_after_a_save_does_not_reopen_it() {
        let t = Instant::now();
        let mut c = Calibration::default();
        let failed = report(1, MagCalStatus::MAG_CAL_FAILED);
        c.on_mag_cal_report(&report(0, MagCalStatus::MAG_CAL_SUCCESS), t);
        c.on_mag_cal_report(&failed, t);
        c.compass_saved(t);
        c.on_mag_cal_report(&failed, t + 10 * S);
        assert_eq!(stage(&c, t), CompassStage::Saved);
        assert!(!c.compass_unfinished());
    }

    #[test]
    fn compass_waits_for_every_compass_of_the_mask() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.compass_started(t);
        assert_eq!(stage(&c, t), CompassStage::Running);
        c.on_mag_cal_progress(&progress(0, 40), t);
        c.on_mag_cal_report(&report(0, MagCalStatus::MAG_CAL_SUCCESS), t);
        assert_eq!(stage(&c, t), CompassStage::Running, "compass 2 not heard yet");
        assert_eq!(c.compass_save(t), None);
        c.on_mag_cal_progress(&progress(1, 80), t);
        assert_eq!(stage(&c, t), CompassStage::Running);
        c.on_mag_cal_report(&report(1, MagCalStatus::MAG_CAL_FAILED_RADIUS), t);
        assert_eq!(stage(&c, t), CompassStage::Review);
        assert_eq!(
            c.compass_save(t),
            Some(CompassSave {
                good_mask: 0b01,
                failed_mask: 0b10
            })
        );
        let list = c.snapshot(t).compass.unwrap().compasses;
        assert_eq!(list[0].result.unwrap().offsets_mgauss, [10.0, -20.0, 30.0]);
        assert_eq!(list[1].state, CompassCalState::BadRadius);
    }

    #[test]
    fn compass_with_no_success_has_nothing_to_save() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_mag_cal_report(&report(0, MagCalStatus::MAG_CAL_FAILED), t);
        c.on_mag_cal_report(&report(1, MagCalStatus::MAG_CAL_FAILED_RESIDUALS_HIGH), t);
        assert_eq!(stage(&c, t), CompassStage::Failed);
        assert_eq!(c.compass_save(t), None);
        assert!(!c.busy(t));
    }

    #[test]
    fn late_messages_do_not_reopen_an_ended_compass_calibration() {
        let t = Instant::now();
        let mut c = Calibration::default();
        c.on_mag_cal_progress(&progress(0, 10), t);
        c.compass_cancelled(t);
        c.on_mag_cal_progress(&progress(0, 11), t + S);
        assert_eq!(stage(&c, t), CompassStage::Cancelled);
        // Later ones are a new calibration, started by someone else.
        c.on_mag_cal_progress(&progress(0, 1), t + CROSSING);
        assert_eq!(stage(&c, t), CompassStage::Running);
    }

    #[test]
    fn autosave_by_another_station_reads_as_saved() {
        let t = Instant::now();
        let mut c = Calibration::default();
        for i in 0..2 {
            let mut m = report(i, MagCalStatus::MAG_CAL_SUCCESS);
            m.autosaved = 1;
            c.on_mag_cal_report(&m, t);
        }
        assert_eq!(stage(&c, t), CompassStage::Saved);
    }
}
