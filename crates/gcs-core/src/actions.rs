//! Flight actions → MAVLink commands, per vehicle type.
//!
//! Checked against ArduPilot master d0846bf (2026-12-11):
//!
//! * Arm/disarm: `MAV_CMD_COMPONENT_ARM_DISARM`; `param2 = 2989` forces
//!   arming past the pre-arm checks, `21196` forces disarming even in flight
//!   (`GCS.h`: `magic_force_arm_value`, `magic_force_arm_disarm_value`).
//! * Mode: `MAV_CMD_DO_SET_MODE` with `MAV_MODE_FLAG_CUSTOM_MODE_ENABLED` and
//!   the mode number in `param2`.
//! * Copter takeoff: `MAV_CMD_NAV_TAKEOFF` with the altitude above home in
//!   `param7`, only in a mode that allows user takeoff (we use GUIDED) and
//!   only while armed (`GCS_MAVLink_Copter.cpp`, `do_user_takeoff_U_m`).
//! * QuadPlane takeoff: the same command, only in GUIDED while armed
//!   (`QuadPlane::do_user_takeoff`). Plane converts the `COMMAND_LONG`
//!   `param7` into the `COMMAND_INT` it expects.
//! * Plane takeoff: there is no MAVLink takeoff for fixed wing; TAKEOFF mode
//!   climbs to `TKOFF_ALT`.
//! * Fly to: `MAV_CMD_DO_REPOSITION`, accepted **only as `COMMAND_INT`**
//!   (`command_long_stores_location`), with `MAV_DO_REPOSITION_FLAGS_CHANGE_MODE`
//!   so the vehicle switches to GUIDED (Copter, Plane, Rover).
//! * Change altitude: Plane has `MAV_CMD_DO_CHANGE_ALTITUDE` (`COMMAND_INT`,
//!   `param1` altitude, `param2` frame). Copter has none, so the guided target
//!   is re-sent with the new altitude via `DO_REPOSITION` (switching to GUIDED).
//! * Speed: `MAV_CMD_DO_CHANGE_SPEED`, `param1` speed type (0 airspeed,
//!   1 groundspeed), `param2` m/s, `param3 = -1` keeps the throttle.
//! * Reboot: `MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN`, `param1 = 1`; with
//!   `param1 = 3` the board stays in its bootloader
//!   (`GCS_MAVLINK::handle_preflight_reboot`). ArduPilot refuses both while
//!   armed unless `param6` forces it, which the GCS never sends.
//! * Restart scripts: `MAV_CMD_SCRIPTING`, `param1 = 3`
//!   (`AP_Scripting::handle_command_int_packet`). Accepted even when
//!   scripting is off (`SCR_ENABLE` = 0), and then does nothing.
//! * Start mission: `MAV_CMD_MISSION_START` with `param1 = param2 = 0`
//!   (other first/last items are refused). Copter, Plane and Rover switch to
//!   AUTO; Copter also sets "auto-armed" even when disarmed, so arming later
//!   in AUTO would take off at once. We therefore send it only while armed.
//!   Copter refuses AUTO on the ground unless the mission starts with a
//!   takeoff (`ModeAuto::init`: "Auto: Missing Takeoff Cmd").
//! * Run pre-arm checks: `MAV_CMD_RUN_PREARM_CHECKS` with no parameters.
//!   ArduPilot answers `TEMPORARILY_REJECTED` while armed, otherwise runs
//!   `AP_Arming::pre_arm_checks(true)` at once, which sends each failure as
//!   a `PreArm:` STATUSTEXT (`GCS_MAVLINK::handle_command_run_prearm_checks`).
//!   Without it the vehicle repeats them only every 30 s
//!   (`PREARM_DISPLAY_PERIOD`). It never arms.
//! * Motor test (Copter): `MAV_CMD_DO_MOTOR_TEST`, `param1` the test-order
//!   number (1 = motor A), `param2` throttle type (0 percent), `param3`
//!   throttle, `param4` time in s, `param5` how many motors in sequence
//!   (`Copter::mavlink_motor_test_start`, `motor_test.cpp`). Percent maps
//!   onto `MOT_PWM_MIN`…`MOT_PWM_MAX`. The vehicle refuses unless landed,
//!   its safety switch is off and RC is calibrated, arms its motors itself
//!   and **turns the radio and GCS failsafes off** until the test ends; no
//!   heartbeat check stops it, only the time. A second command while a test
//!   runs replaces it, which [`crate::motor_hold`] uses to keep a motor
//!   spinning, and with time 0 to stop it. ArduPilot does not refuse a test
//!   while armed on the ground (checked in SITL), so the GCS only starts it
//!   while disarmed, counting a just-accepted arm command as armed. Nor
//!   while a calibration runs: the pilot is holding the vehicle.
//! * Accelerometer and level calibration: `MAV_CMD_PREFLIGHT_CALIBRATION`
//!   with `param5` 1 (six positions) or 2 (level). Both calibrate the gyros
//!   first and answer only after that, so the vehicle may be silent for many
//!   seconds; neither is resent, a second level calibration would follow the
//!   first. Refused while armed ("Disarm to allow calibration").
//!   `MAV_CMD_ACCELCAL_VEHICLE_POS` with the pose number answers the
//!   vehicle's own request for it (see [`crate::calibration`]).
//! * Compass calibration: `MAV_CMD_DO_START_MAG_CAL` with `param1` 0 (every
//!   compass in use), no retry, **no autosave**, no delay, no autoreboot;
//!   `MAV_CMD_DO_ACCEPT_MAG_CAL` stores the compasses in the `param1` mask
//!   and `MAV_CMD_DO_CANCEL_MAG_CAL` stops those in it (0 = all)
//!   (`Compass::handle_mag_cal_command`). Refused while armed.

use std::time::Duration;

use gcs_proto::dialect::{MavCmd, MavFrame};
use gcs_types::{AccelPose, ActionUnavailable, GlobalPosition, GuidedTarget, VehicleAction, VehicleClass};

use crate::calibration::{CompassSave, pose_number};
use crate::commands::ACK_TIMEOUT;
use crate::motor_hold::{self, HoldTarget};

/// `param2` of `MAV_CMD_COMPONENT_ARM_DISARM` that skips the pre-arm checks.
pub const FORCE_ARM_MAGIC: f32 = 2989.0;
/// `param2` of `MAV_CMD_COMPONENT_ARM_DISARM` that disarms even in flight.
pub const FORCE_DISARM_MAGIC: f32 = 21196.0;
/// `MAV_MODE_FLAG_CUSTOM_MODE_ENABLED`, `param1` of `DO_SET_MODE`.
const CUSTOM_MODE_ENABLED: f32 = 1.0;
/// `MAV_DO_REPOSITION_FLAGS_CHANGE_MODE`.
const REPOSITION_CHANGE_MODE: f32 = 1.0;
/// `SPEED_TYPE_AIRSPEED` / `SPEED_TYPE_GROUNDSPEED`.
const SPEED_TYPE_AIRSPEED: f32 = 0.0;
const SPEED_TYPE_GROUNDSPEED: f32 = 1.0;
/// `param1 = 1` of `PREFLIGHT_REBOOT_SHUTDOWN`: reboot the autopilot.
const REBOOT_AUTOPILOT: f32 = 1.0;
/// `REBOOT_SHUTDOWN_ACTION_REBOOT_TO_BOOTLOADER`.
const REBOOT_TO_BOOTLOADER: f32 = 3.0;
/// `SCRIPTING_CMD_STOP_AND_RESTART`, `param1` of `SCRIPTING`.
const SCRIPTING_RESTART: f32 = 3.0;
/// `param5` of `PREFLIGHT_CALIBRATION`
/// (`PREFLIGHT_CALIBRATION_ACCELEROMETER_FULL` and `_TRIM`).
const ACCEL_CALIBRATION_FULL: f32 = 1.0;
const ACCEL_CALIBRATION_TRIM: f32 = 2.0;
/// ArduPilot expects its gyro calibration to take up to 30 s
/// (`EXPECT_DELAY_MS(30000)`), then answers.
const GYRO_CALIBRATION_TIMEOUT: Duration = Duration::from_secs(30);
/// Starting stores a few parameters before the answer.
const COMPASS_START_TIMEOUT: Duration = Duration::from_secs(5);
/// `MOTOR_TEST_THROTTLE_PERCENT`, `param2` of `DO_MOTOR_TEST`.
const MOTOR_TEST_THROTTLE_PERCENT: f32 = 0.0;
/// Highest motor test throttle the GCS sends, in percent. ArduPilot stops a
/// test above 100 %.
pub const MOTOR_TEST_MAX_THROTTLE_PCT: f32 = 100.0;
/// Most motors a frame has (dodeca-hexa), so the highest test-order number.
pub const MOTOR_TEST_MAX_MOTORS: u8 = 12;
/// `DO_MOTOR_TEST` for one motor, for `time_s`; 0 ends a running test.
fn motor_test(motor: u8, throttle_pct: f32, time_s: f32) -> Step {
    const ONE_MOTOR: f32 = 1.0;
    Step::long(
        MavCmd::MAV_CMD_DO_MOTOR_TEST,
        [
            f32::from(motor),
            MOTOR_TEST_THROTTLE_PERCENT,
            throttle_pct,
            time_s,
            ONE_MOTOR,
            0.,
            0.,
        ],
    )
}

/// The start of a held motor test, and each keep-alive.
pub fn motor_test_step(motor: u8, throttle_pct: f32) -> Step {
    motor_test(motor, throttle_pct, motor_hold::TIMEOUT.as_secs_f32())
}

/// Ends the running motor test. Without one, it starts a test with no time:
/// the vehicle arms its motors, gives them no throttle and disarms them at
/// once. So only send it while a motor may run.
pub fn motor_test_stop_step() -> Step {
    motor_test(1, 0.0, 0.0)
}

/// Whether the GCS may hold these motors at this throttle.
pub fn motor_hold_in_range(target: HoldTarget) -> bool {
    let end = u16::from(target.motor) + u16::from(target.count);
    target.motor >= 1
        && target.count >= 1
        && end <= u16::from(MOTOR_TEST_MAX_MOTORS) + 1
        && target.throttle_pct > 0.0
        && target.throttle_pct <= MOTOR_TEST_MAX_THROTTLE_PCT
}

/// Mode numbers the actions use (see [`crate::modes`]).
pub mod mode {
    pub const COPTER_GUIDED: u32 = 4;
    pub const COPTER_RTL: u32 = 6;
    pub const COPTER_LAND: u32 = 9;
    pub const PLANE_RTL: u32 = 11;
    pub const PLANE_TAKEOFF: u32 = 13;
    pub const PLANE_GUIDED: u32 = 15;
    pub const PLANE_QLAND: u32 = 20;
    pub const ROVER_HOLD: u32 = 4;
    pub const ROVER_RTL: u32 = 11;
    pub const ROVER_GUIDED: u32 = 15;
}

/// One command to send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Long {
        command: MavCmd,
        params: [f32; 7],
    },
    /// `COMMAND_INT` with a global position (`frame` altitude reference).
    Int {
        command: MavCmd,
        frame: MavFrame,
        params: [f32; 4],
        lat_deg: f64,
        lon_deg: f64,
        alt_m: f32,
    },
}

impl Step {
    pub fn command(&self) -> MavCmd {
        match self {
            Step::Long { command, .. } | Step::Int { command, .. } => *command,
        }
    }

    fn long(command: MavCmd, params: [f32; 7]) -> Self {
        Step::Long { command, params }
    }

    fn set_mode(mode: u32) -> Self {
        Self::long(
            MavCmd::MAV_CMD_DO_SET_MODE,
            [CUSTOM_MODE_ENABLED, mode as f32, 0., 0., 0., 0., 0.],
        )
    }

    fn arm(arm: bool, magic: f32) -> Self {
        Self::long(
            MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
            [f32::from(u8::from(arm)), magic, 0., 0., 0., 0., 0.],
        )
    }

    fn reposition(target: GuidedTarget, change_mode: bool) -> Self {
        Step::Int {
            command: MavCmd::MAV_CMD_DO_REPOSITION,
            frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            // param1 −1: default speed; param3 0: default loiter radius
            // (Plane); param4 NaN: keep yaw / loiter direction.
            params: [
                -1.0,
                if change_mode { REPOSITION_CHANGE_MODE } else { 0.0 },
                0.0,
                f32::NAN,
            ],
            lat_deg: target.lat_deg,
            lon_deg: target.lon_deg,
            alt_m: target.alt_rel_m,
        }
    }
}

/// What the planner needs to know about the vehicle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleView {
    pub class: VehicleClass,
    pub armed: bool,
    pub custom_mode: u32,
    pub position: Option<GlobalPosition>,
    pub guided_target: Option<GuidedTarget>,
    /// This GCS holds a motor test on it ([`crate::motor_hold`]).
    pub motor_test_running: bool,
    /// This GCS sent an arm command that is unanswered, or was accepted
    /// moments ago and no heartbeat may show it yet
    /// ([`ARM_HEARTBEAT_GRACE`]). Arming by RC or another GCS shows only
    /// with the next heartbeat (up to 1 s).
    pub arming: bool,
    /// A calibration runs on it, or its start is still unanswered.
    pub calibrating: bool,
    /// It has not answered the last pose, save or cancel yet.
    pub calibration_answer_due: bool,
    /// The pose its accelerometer calibration waits for.
    pub accel_pose: Option<AccelPose>,
    /// The compass results waiting to be saved.
    pub compass_save: Option<CompassSave>,
}

/// How long after an accepted arm command the vehicle counts as armed for
/// the motor test even if no heartbeat says so yet (heartbeats come at
/// 1 Hz).
pub const ARM_HEARTBEAT_GRACE: Duration = Duration::from_secs(3);

/// How long to wait for the answer to an action that is sent only once;
/// `None` for one that is resent as usual.
pub fn once_timeout(action: VehicleAction) -> Option<Duration> {
    match action {
        // Resent after the slider went down, a start would spin the motor;
        // a second "in position" could be taken for the next pose.
        VehicleAction::MotorTestHold { .. } | VehicleAction::ConfirmAccelPose { .. } => Some(ACK_TIMEOUT),
        VehicleAction::StartAccelCalibration | VehicleAction::CalibrateLevel => {
            Some(GYRO_CALIBRATION_TIMEOUT)
        }
        VehicleAction::StartCompassCalibration => Some(COMPASS_START_TIMEOUT),
        _ => None,
    }
}

/// Starts a calibration. Until it is answered no motor may turn, and no
/// second one may start: answers name only the command, not the kind.
pub fn starts_calibration(action: VehicleAction) -> bool {
    matches!(
        action,
        VehicleAction::StartAccelCalibration
            | VehicleAction::CalibrateLevel
            | VehicleAction::StartCompassCalibration
    )
}

/// Answers or ends a calibration that runs: one such command at a time.
pub fn steers_calibration(action: VehicleAction) -> bool {
    matches!(
        action,
        VehicleAction::ConfirmAccelPose { .. }
            | VehicleAction::SaveCompassCalibration
            | VehicleAction::CancelCompassCalibration
    )
}

/// GUIDED's mode number for a vehicle family.
pub fn guided_mode(class: VehicleClass) -> Option<u32> {
    match class {
        VehicleClass::Copter => Some(mode::COPTER_GUIDED),
        VehicleClass::Plane | VehicleClass::QuadPlane => Some(mode::PLANE_GUIDED),
        VehicleClass::Rover | VehicleClass::Boat => Some(mode::ROVER_GUIDED),
        VehicleClass::Sub | VehicleClass::Other => None,
    }
}

/// The commands for `action`, in order, or why it cannot be done.
pub fn plan(action: VehicleAction, v: &VehicleView) -> Result<Vec<Step>, ActionUnavailable> {
    use ActionUnavailable::{
        Armed, Calibrating, CalibrationMoved, MotorTestRunning, NoPosition, NotArmed, NotSupported,
        OutOfRange,
    };
    use VehicleClass as C;
    let supported = |ok: bool| if ok { Ok(()) } else { Err(NotSupported) };
    let ardupilot = !matches!(v.class, C::Sub | C::Other);
    let can_calibrate = || {
        supported(ardupilot)?;
        if v.armed || v.arming {
            return Err(Armed);
        }
        if v.calibrating {
            return Err(Calibrating);
        }
        Ok(())
    };
    let calibrate_accel = |kind| {
        Step::long(
            MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
            [0., 0., 0., 0., kind, 0., 0.],
        )
    };
    let compass = |command, mask: u8| Step::long(command, [f32::from(mask), 0., 0., 0., 0., 0., 0.]);

    Ok(match action {
        VehicleAction::Arm => vec![Step::arm(true, 0.0)],
        VehicleAction::ForceArm => vec![Step::arm(true, FORCE_ARM_MAGIC)],
        VehicleAction::Disarm => vec![Step::arm(false, 0.0)],
        VehicleAction::EmergencyStop => vec![Step::arm(false, FORCE_DISARM_MAGIC)],
        VehicleAction::SetMode { custom_mode } => {
            supported(ardupilot)?;
            vec![Step::set_mode(custom_mode)]
        }
        VehicleAction::Takeoff { alt_rel_m } => {
            supported(matches!(v.class, C::Copter | C::Plane | C::QuadPlane))?;
            if !v.armed {
                return Err(NotArmed);
            }
            if v.class == C::Plane {
                vec![Step::set_mode(mode::PLANE_TAKEOFF)]
            } else {
                let guided = guided_mode(v.class).ok_or(NotSupported)?;
                let mut steps = Vec::new();
                if v.custom_mode != guided {
                    steps.push(Step::set_mode(guided));
                }
                steps.push(Step::long(
                    MavCmd::MAV_CMD_NAV_TAKEOFF,
                    [0., 0., 0., f32::NAN, 0., 0., alt_rel_m],
                ));
                steps
            }
        }
        VehicleAction::Land => match v.class {
            C::Copter => vec![Step::set_mode(mode::COPTER_LAND)],
            C::QuadPlane => vec![Step::set_mode(mode::PLANE_QLAND)],
            _ => return Err(NotSupported),
        },
        VehicleAction::ReturnToLaunch => match v.class {
            C::Copter => vec![Step::set_mode(mode::COPTER_RTL)],
            C::Plane | C::QuadPlane => vec![Step::set_mode(mode::PLANE_RTL)],
            C::Rover | C::Boat => vec![Step::set_mode(mode::ROVER_RTL)],
            _ => return Err(NotSupported),
        },
        VehicleAction::Hold => match v.class {
            C::Rover | C::Boat => vec![Step::set_mode(mode::ROVER_HOLD)],
            _ => return Err(NotSupported),
        },
        VehicleAction::FlyTo {
            lat_deg,
            lon_deg,
            alt_rel_m,
        } => {
            supported(guided_mode(v.class).is_some())?;
            if !v.armed {
                return Err(NotArmed);
            }
            vec![Step::reposition(
                GuidedTarget {
                    lat_deg,
                    lon_deg,
                    alt_rel_m,
                },
                true,
            )]
        }
        VehicleAction::ChangeAltitude { alt_rel_m } => match v.class {
            C::Plane | C::QuadPlane => vec![Step::Int {
                command: MavCmd::MAV_CMD_DO_CHANGE_ALTITUDE,
                frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                params: [
                    alt_rel_m,
                    MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT as u32 as f32,
                    0.,
                    0.,
                ],
                lat_deg: 0.0,
                lon_deg: 0.0,
                alt_m: 0.0,
            }],
            C::Copter => {
                if !v.armed {
                    return Err(NotArmed);
                }
                // Keep going where it was going; else hold position.
                let (lat_deg, lon_deg) = match (v.guided_target, place(v)) {
                    (Some(t), _) if v.custom_mode == mode::COPTER_GUIDED => (t.lat_deg, t.lon_deg),
                    (_, Some(place)) => place,
                    (_, None) => return Err(NoPosition),
                };
                vec![Step::reposition(
                    GuidedTarget {
                        lat_deg,
                        lon_deg,
                        alt_rel_m,
                    },
                    true,
                )]
            }
            _ => return Err(NotSupported),
        },
        VehicleAction::ChangeSpeed { speed_mps } => {
            let kind = match v.class {
                C::Plane | C::QuadPlane => SPEED_TYPE_AIRSPEED,
                C::Copter | C::Rover | C::Boat => SPEED_TYPE_GROUNDSPEED,
                _ => return Err(NotSupported),
            };
            vec![Step::long(
                MavCmd::MAV_CMD_DO_CHANGE_SPEED,
                [kind, speed_mps, -1., 0., 0., 0., 0.],
            )]
        }
        VehicleAction::Reboot => {
            if v.armed {
                return Err(Armed);
            }
            vec![Step::long(
                MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
                [REBOOT_AUTOPILOT, 0., 0., 0., 0., 0., 0.],
            )]
        }
        VehicleAction::RebootToBootloader { .. } => {
            if v.motor_test_running {
                return Err(MotorTestRunning);
            }
            if v.armed || v.arming {
                return Err(Armed);
            }
            vec![Step::long(
                MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN,
                [REBOOT_TO_BOOTLOADER, 0., 0., 0., 0., 0., 0.],
            )]
        }
        VehicleAction::RestartScripts => {
            supported(ardupilot)?;
            if v.armed || v.arming {
                return Err(Armed);
            }
            vec![Step::long(
                MavCmd::MAV_CMD_SCRIPTING,
                [SCRIPTING_RESTART, 0., 0., 0., 0., 0., 0.],
            )]
        }
        VehicleAction::RunPrearmChecks => {
            supported(ardupilot)?;
            if v.armed {
                return Err(Armed);
            }
            vec![Step::long(MavCmd::MAV_CMD_RUN_PREARM_CHECKS, [0.; 7])]
        }
        VehicleAction::StartMission => {
            if !matches!(v.class, C::Copter | C::Plane | C::QuadPlane | C::Rover | C::Boat) {
                return Err(NotSupported);
            }
            if !v.armed {
                return Err(NotArmed);
            }
            // Whether there is a mission is the vehicle's call: ArduPilot
            // sends MISSION_CURRENT.total as num_commands - 1 (home
            // excluded, GCS_Common.cpp), so an empty mission and firmware
            // without the field both read 0. AUTO refuses an empty mission.
            vec![Step::long(MavCmd::MAV_CMD_MISSION_START, [0.; 7])]
        }
        VehicleAction::MotorTestHold {
            motor,
            count,
            throttle_pct,
        } => {
            supported(v.class == C::Copter)?;
            // The vehicle reports itself armed while its own test runs, so
            // a running test is named first.
            if v.motor_test_running {
                return Err(MotorTestRunning);
            }
            // ArduPilot itself accepts a motor test while armed on the
            // ground (it only checks "landed"), so this is the guard.
            if v.armed || v.arming {
                return Err(Armed);
            }
            if v.calibrating {
                return Err(Calibrating);
            }
            if !motor_hold_in_range(HoldTarget {
                motor,
                count,
                throttle_pct,
            }) {
                return Err(OutOfRange);
            }
            vec![motor_test_step(motor, throttle_pct)]
        }
        // The core answers these itself while a hold runs.
        VehicleAction::MotorTestUpdate { .. } => return Err(ActionUnavailable::MotorTestEnded),
        VehicleAction::MotorTestStop => Vec::new(),
        VehicleAction::StartAccelCalibration => {
            can_calibrate()?;
            vec![calibrate_accel(ACCEL_CALIBRATION_FULL)]
        }
        VehicleAction::ConfirmAccelPose { pose } => {
            if v.accel_pose != Some(pose) || v.calibration_answer_due {
                return Err(CalibrationMoved);
            }
            vec![Step::long(
                MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
                [pose_number(pose), 0., 0., 0., 0., 0., 0.],
            )]
        }
        VehicleAction::CalibrateLevel => {
            can_calibrate()?;
            vec![calibrate_accel(ACCEL_CALIBRATION_TRIM)]
        }
        VehicleAction::StartCompassCalibration => {
            can_calibrate()?;
            vec![compass(MavCmd::MAV_CMD_DO_START_MAG_CAL, 0)]
        }
        VehicleAction::SaveCompassCalibration => {
            // A save that crosses a cancel would be accepted and store nothing.
            if v.calibration_answer_due {
                return Err(CalibrationMoved);
            }
            let save = v.compass_save.ok_or(CalibrationMoved)?;
            let mut steps = vec![compass(MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL, save.good_mask)];
            if save.failed_mask != 0 {
                steps.push(compass(MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL, save.failed_mask));
            }
            steps
        }
        VehicleAction::CancelCompassCalibration => {
            supported(ardupilot)?;
            if v.calibration_answer_due {
                return Err(CalibrationMoved);
            }
            vec![compass(MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL, 0)]
        }
    })
}

/// Where the vehicle is, if it knows.
fn place(v: &VehicleView) -> Option<(f64, f64)> {
    let p = v.position?;
    Some((p.lat_deg?, p.lon_deg?))
}

/// The guided target an accepted action leaves behind.
pub fn resulting_target(action: VehicleAction, v: &VehicleView) -> Option<GuidedTarget> {
    match action {
        VehicleAction::FlyTo {
            lat_deg,
            lon_deg,
            alt_rel_m,
        } => Some(GuidedTarget {
            lat_deg,
            lon_deg,
            alt_rel_m,
        }),
        VehicleAction::ChangeAltitude { alt_rel_m } => {
            let base = v
                .guided_target
                .map(|t| (t.lat_deg, t.lon_deg))
                .or_else(|| (v.class == VehicleClass::Copter).then(|| place(v)).flatten())?;
            Some(GuidedTarget {
                lat_deg: base.0,
                lon_deg: base.1,
                alt_rel_m,
            })
        }
        _ => v.guided_target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(class: VehicleClass, armed: bool, custom_mode: u32) -> VehicleView {
        VehicleView {
            class,
            armed,
            custom_mode,
            position: None,
            guided_target: None,
            motor_test_running: false,
            arming: false,
            calibrating: false,
            calibration_answer_due: false,
            accel_pose: None,
            compass_save: None,
        }
    }

    fn long(step: &Step) -> (MavCmd, [f32; 7]) {
        match step {
            Step::Long { command, params } => (*command, *params),
            Step::Int { .. } => panic!("expected COMMAND_LONG, got {step:?}"),
        }
    }

    #[test]
    fn arm_and_force_values() {
        let v = view(VehicleClass::Copter, false, 0);
        let (cmd, p) = long(&plan(VehicleAction::Arm, &v).unwrap()[0]);
        assert_eq!(
            (cmd, p[0], p[1]),
            (MavCmd::MAV_CMD_COMPONENT_ARM_DISARM, 1.0, 0.0)
        );
        let (_, p) = long(&plan(VehicleAction::ForceArm, &v).unwrap()[0]);
        assert_eq!((p[0], p[1]), (1.0, 2989.0));
        let (_, p) = long(&plan(VehicleAction::Disarm, &v).unwrap()[0]);
        assert_eq!((p[0], p[1]), (0.0, 0.0));
        let (_, p) = long(&plan(VehicleAction::EmergencyStop, &v).unwrap()[0]);
        assert_eq!((p[0], p[1]), (0.0, 21196.0));
    }

    #[test]
    fn copter_takeoff_switches_to_guided_first() {
        let steps = plan(
            VehicleAction::Takeoff { alt_rel_m: 20.0 },
            &view(VehicleClass::Copter, true, 0),
        )
        .unwrap();
        assert_eq!(steps.len(), 2);
        let (cmd, p) = long(&steps[0]);
        assert_eq!((cmd, p[0], p[1]), (MavCmd::MAV_CMD_DO_SET_MODE, 1.0, 4.0));
        let (cmd, p) = long(&steps[1]);
        assert_eq!((cmd, p[6]), (MavCmd::MAV_CMD_NAV_TAKEOFF, 20.0));

        let in_guided = plan(
            VehicleAction::Takeoff { alt_rel_m: 20.0 },
            &view(VehicleClass::Copter, true, mode::COPTER_GUIDED),
        )
        .unwrap();
        assert_eq!(in_guided.len(), 1, "already GUIDED");
    }

    #[test]
    fn takeoff_needs_arming_and_a_flying_vehicle() {
        assert_eq!(
            plan(
                VehicleAction::Takeoff { alt_rel_m: 10.0 },
                &view(VehicleClass::Copter, false, 0)
            ),
            Err(ActionUnavailable::NotArmed)
        );
        assert_eq!(
            plan(
                VehicleAction::Takeoff { alt_rel_m: 10.0 },
                &view(VehicleClass::Rover, true, 0)
            ),
            Err(ActionUnavailable::NotSupported)
        );
    }

    #[test]
    fn plane_takes_off_in_takeoff_mode_and_quadplane_in_guided() {
        let plane = plan(
            VehicleAction::Takeoff { alt_rel_m: 50.0 },
            &view(VehicleClass::Plane, true, 0),
        )
        .unwrap();
        assert_eq!(long(&plane[0]).1[1], mode::PLANE_TAKEOFF as f32);
        let quad = plan(
            VehicleAction::Takeoff { alt_rel_m: 30.0 },
            &view(VehicleClass::QuadPlane, true, 0),
        )
        .unwrap();
        assert_eq!(long(&quad[0]).1[1], mode::PLANE_GUIDED as f32);
        assert_eq!(long(&quad[1]).0, MavCmd::MAV_CMD_NAV_TAKEOFF);
    }

    #[test]
    fn land_rtl_hold_per_family() {
        let mode_of = |a, c| long(&plan(a, &view(c, true, 0)).unwrap()[0]).1[1] as u32;
        assert_eq!(
            mode_of(VehicleAction::Land, VehicleClass::Copter),
            mode::COPTER_LAND
        );
        assert_eq!(
            mode_of(VehicleAction::Land, VehicleClass::QuadPlane),
            mode::PLANE_QLAND
        );
        assert_eq!(
            plan(VehicleAction::Land, &view(VehicleClass::Plane, true, 0)),
            Err(ActionUnavailable::NotSupported)
        );
        assert_eq!(
            mode_of(VehicleAction::ReturnToLaunch, VehicleClass::Copter),
            mode::COPTER_RTL
        );
        assert_eq!(
            mode_of(VehicleAction::ReturnToLaunch, VehicleClass::Plane),
            mode::PLANE_RTL
        );
        assert_eq!(
            mode_of(VehicleAction::ReturnToLaunch, VehicleClass::Boat),
            mode::ROVER_RTL
        );
        assert_eq!(
            mode_of(VehicleAction::Hold, VehicleClass::Rover),
            mode::ROVER_HOLD
        );
    }

    #[test]
    fn fly_to_is_a_command_int_reposition_that_changes_mode() {
        let steps = plan(
            VehicleAction::FlyTo {
                lat_deg: 47.2,
                lon_deg: 8.6,
                alt_rel_m: 25.0,
            },
            &view(VehicleClass::Copter, true, 0),
        )
        .unwrap();
        match steps[0] {
            Step::Int {
                command,
                frame,
                params,
                lat_deg,
                alt_m,
                ..
            } => {
                assert_eq!(command, MavCmd::MAV_CMD_DO_REPOSITION);
                assert_eq!(frame, MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT);
                assert_eq!(params[1], 1.0, "MAV_DO_REPOSITION_FLAGS_CHANGE_MODE");
                assert_eq!((lat_deg, alt_m), (47.2, 25.0));
            }
            Step::Long { .. } => panic!("DO_REPOSITION must be COMMAND_INT"),
        }
    }

    #[test]
    fn copter_altitude_change_keeps_the_guided_target() {
        let mut v = view(VehicleClass::Copter, true, mode::COPTER_GUIDED);
        v.guided_target = Some(GuidedTarget {
            lat_deg: 1.0,
            lon_deg: 2.0,
            alt_rel_m: 10.0,
        });
        let steps = plan(VehicleAction::ChangeAltitude { alt_rel_m: 40.0 }, &v).unwrap();
        assert!(matches!(
            steps[0],
            Step::Int {
                lat_deg: 1.0,
                lon_deg: 2.0,
                alt_m: 40.0,
                ..
            }
        ));
        assert_eq!(
            resulting_target(VehicleAction::ChangeAltitude { alt_rel_m: 40.0 }, &v),
            Some(GuidedTarget {
                lat_deg: 1.0,
                lon_deg: 2.0,
                alt_rel_m: 40.0
            })
        );
        v.guided_target = None;
        assert_eq!(
            plan(VehicleAction::ChangeAltitude { alt_rel_m: 40.0 }, &v),
            Err(ActionUnavailable::NoPosition)
        );
    }

    #[test]
    fn plane_altitude_uses_do_change_altitude() {
        let steps = plan(
            VehicleAction::ChangeAltitude { alt_rel_m: 120.0 },
            &view(VehicleClass::Plane, true, 0),
        )
        .unwrap();
        assert!(matches!(
            steps[0],
            Step::Int {
                command: MavCmd::MAV_CMD_DO_CHANGE_ALTITUDE,
                params: [120.0, 3.0, _, _],
                ..
            }
        ));
    }

    #[test]
    fn speed_type_follows_the_family() {
        let kind = |c| {
            long(&plan(VehicleAction::ChangeSpeed { speed_mps: 5.0 }, &view(c, true, 0)).unwrap()[0]).1[0]
        };
        assert_eq!(kind(VehicleClass::Copter), SPEED_TYPE_GROUNDSPEED);
        assert_eq!(kind(VehicleClass::Plane), SPEED_TYPE_AIRSPEED);
        assert_eq!(kind(VehicleClass::Rover), SPEED_TYPE_GROUNDSPEED);
    }

    #[test]
    fn prearm_checks_run_only_when_disarmed() {
        assert_eq!(
            plan(
                VehicleAction::RunPrearmChecks,
                &view(VehicleClass::Copter, true, 0)
            ),
            Err(ActionUnavailable::Armed)
        );
        let steps = plan(
            VehicleAction::RunPrearmChecks,
            &view(VehicleClass::Plane, false, 0),
        )
        .unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(long(&steps[0]), (MavCmd::MAV_CMD_RUN_PREARM_CHECKS, [0.; 7]));
        assert_eq!(
            plan(
                VehicleAction::RunPrearmChecks,
                &view(VehicleClass::Other, false, 0)
            ),
            Err(ActionUnavailable::NotSupported)
        );
    }

    fn hold(motor: u8, count: u8, throttle_pct: f32) -> VehicleAction {
        VehicleAction::MotorTestHold {
            motor,
            count,
            throttle_pct,
        }
    }

    #[test]
    fn motor_hold_starts_one_motor_with_a_short_timeout() {
        let copter = view(VehicleClass::Copter, false, 0);
        for count in [1, 4] {
            let steps = plan(hold(1, count, 15.0), &copter).unwrap();
            assert_eq!(steps.len(), 1);
            assert_eq!(
                long(&steps[0]),
                (MavCmd::MAV_CMD_DO_MOTOR_TEST, [1., 0., 15., 1.5, 1., 0., 0.])
            );
        }
        assert_eq!(
            long(&motor_test_stop_step()),
            (MavCmd::MAV_CMD_DO_MOTOR_TEST, [1., 0., 0., 0., 1., 0., 0.])
        );
    }

    #[test]
    fn motor_hold_refused_while_armed_running_or_out_of_limits() {
        let copter = view(VehicleClass::Copter, false, 0);
        assert_eq!(
            plan(hold(1, 1, 10.0), &view(VehicleClass::Copter, true, 0)),
            Err(ActionUnavailable::Armed)
        );
        let just_armed = VehicleView {
            arming: true,
            ..copter
        };
        assert_eq!(plan(hold(1, 1, 10.0), &just_armed), Err(ActionUnavailable::Armed));
        // Armed by its own test: named as the running test.
        let running = VehicleView {
            motor_test_running: true,
            ..view(VehicleClass::Copter, true, 0)
        };
        assert_eq!(
            plan(hold(1, 1, 10.0), &running),
            Err(ActionUnavailable::MotorTestRunning)
        );
        for bad in [
            hold(0, 1, 10.0),
            hold(1, 0, 10.0),
            hold(13, 1, 10.0),
            hold(10, 4, 10.0),
            hold(1, 1, 100.5),
            hold(1, 1, 0.0),
            hold(1, 1, -1.0),
            hold(1, 1, f32::NAN),
        ] {
            assert_eq!(plan(bad, &copter), Err(ActionUnavailable::OutOfRange), "{bad:?}");
        }
        assert!(plan(hold(9, 4, 100.0), &copter).is_ok());
        assert_eq!(
            plan(hold(1, 1, 10.0), &view(VehicleClass::Plane, false, 0)),
            Err(ActionUnavailable::NotSupported)
        );
    }

    #[test]
    fn reboot_only_when_disarmed() {
        assert_eq!(
            plan(VehicleAction::Reboot, &view(VehicleClass::Copter, true, 0)),
            Err(ActionUnavailable::Armed)
        );
        assert!(plan(VehicleAction::Reboot, &view(VehicleClass::Copter, false, 0)).is_ok());
        assert_eq!(
            plan(
                VehicleAction::RestartScripts,
                &view(VehicleClass::Copter, true, 0)
            ),
            Err(ActionUnavailable::Armed)
        );
        assert!(
            plan(
                VehicleAction::RestartScripts,
                &view(VehicleClass::Copter, false, 0)
            )
            .is_ok()
        );
    }

    #[test]
    fn goes_to_the_bootloader_only_when_disarmed() {
        let mut v = view(VehicleClass::Sub, false, 0);
        let (cmd, p) = long(&plan(VehicleAction::RebootToBootloader { link: 1 }, &v).unwrap()[0]);
        assert_eq!(cmd, MavCmd::MAV_CMD_PREFLIGHT_REBOOT_SHUTDOWN);
        // Never with the magic number in param6 that forces it while armed.
        assert_eq!(p, [3., 0., 0., 0., 0., 0., 0.]);
        v.arming = true;
        assert_eq!(
            plan(VehicleAction::RebootToBootloader { link: 1 }, &v),
            Err(ActionUnavailable::Armed)
        );
        v = view(VehicleClass::Copter, true, 0);
        assert_eq!(
            plan(VehicleAction::RebootToBootloader { link: 1 }, &v),
            Err(ActionUnavailable::Armed)
        );
    }

    #[test]
    fn start_mission_only_while_armed() {
        let mut v = view(VehicleClass::Copter, false, 0);
        assert_eq!(
            plan(VehicleAction::StartMission, &v),
            Err(ActionUnavailable::NotArmed)
        );
        v.armed = true;
        let steps = plan(VehicleAction::StartMission, &v).expect("planned");
        assert_eq!(long(&steps[0]), (MavCmd::MAV_CMD_MISSION_START, [0.; 7]));
        let sub = view(VehicleClass::Sub, true, 0);
        assert_eq!(
            plan(VehicleAction::StartMission, &sub),
            Err(ActionUnavailable::NotSupported)
        );
    }

    /// `(command, param1, param5)` of each step.
    fn sent(action: VehicleAction, v: &VehicleView) -> Vec<(MavCmd, f32, f32)> {
        plan(action, v)
            .unwrap()
            .into_iter()
            .map(|s| match s {
                Step::Long { command, params } => (command, params[0], params[4]),
                Step::Int { .. } => panic!("long expected"),
            })
            .collect()
    }

    #[test]
    fn calibrations_start_only_disarmed_and_one_at_a_time() {
        let v = view(VehicleClass::Copter, false, 0);
        let starts = [
            (
                VehicleAction::StartAccelCalibration,
                (MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION, 0., 1.),
            ),
            (
                VehicleAction::CalibrateLevel,
                (MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION, 0., 2.),
            ),
            (
                VehicleAction::StartCompassCalibration,
                (MavCmd::MAV_CMD_DO_START_MAG_CAL, 0., 0.),
            ),
        ];
        for (action, step) in starts {
            assert_eq!(sent(action, &v), [step]);
            assert!(once_timeout(action).is_some(), "{action:?} must not be resent");
            for refused in [
                VehicleView { armed: true, ..v },
                VehicleView { arming: true, ..v },
            ] {
                assert_eq!(plan(action, &refused), Err(ActionUnavailable::Armed));
            }
            let busy = VehicleView {
                calibrating: true,
                ..v
            };
            assert_eq!(plan(action, &busy), Err(ActionUnavailable::Calibrating));
        }
        // Autosave (param3) stays off: the pilot reviews first.
        let start = plan(VehicleAction::StartCompassCalibration, &v).unwrap();
        assert_eq!(start, [Step::long(MavCmd::MAV_CMD_DO_START_MAG_CAL, [0.; 7])]);
    }

    #[test]
    fn no_motor_spins_while_a_calibration_runs() {
        let v = VehicleView {
            calibrating: true,
            ..view(VehicleClass::Copter, false, 0)
        };
        let test = VehicleAction::MotorTestHold {
            motor: 1,
            count: 1,
            throttle_pct: 5.0,
        };
        assert_eq!(plan(test, &v), Err(ActionUnavailable::Calibrating));
    }

    #[test]
    fn a_reboot_can_end_a_running_calibration() {
        let v = VehicleView {
            calibrating: true,
            ..view(VehicleClass::Copter, false, 0)
        };
        assert!(plan(VehicleAction::Reboot, &v).is_ok());
    }

    #[test]
    fn a_pose_is_confirmed_only_while_the_vehicle_waits_for_it() {
        let v = VehicleView {
            accel_pose: Some(AccelPose::NoseUp),
            ..view(VehicleClass::Copter, false, 0)
        };
        let confirm = |pose| VehicleAction::ConfirmAccelPose { pose };
        assert_eq!(
            sent(confirm(AccelPose::NoseUp), &v),
            [(MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS, 5., 0.)]
        );
        assert_eq!(
            plan(confirm(AccelPose::Back), &v),
            Err(ActionUnavailable::CalibrationMoved)
        );
    }

    #[test]
    fn saving_stores_the_good_compasses_and_drops_the_failed_ones() {
        let mut v = view(VehicleClass::Copter, false, 0);
        let save = VehicleAction::SaveCompassCalibration;
        assert_eq!(plan(save, &v), Err(ActionUnavailable::CalibrationMoved));
        v.compass_save = Some(CompassSave {
            good_mask: 0b101,
            failed_mask: 0b010,
        });
        assert_eq!(
            sent(save, &v),
            [
                (MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL, 5., 0.),
                (MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL, 2., 0.)
            ]
        );
        v.compass_save = Some(CompassSave {
            good_mask: 0b001,
            failed_mask: 0,
        });
        // A cancel with mask 0 would mean every compass.
        assert_eq!(sent(save, &v).len(), 1);
    }
}
