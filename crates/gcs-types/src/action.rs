//! Flight actions the UI asks for, and how they ended.
//!
//! An action is what the pilot means ("take off to 20 m"); the core turns it
//! into one or more MAVLink commands for the vehicle's type and sends them in
//! order (see `gcs-core::actions`).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::calibration::AccelPose;
use crate::link::LinkId;

/// What the pilot wants the vehicle to do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VehicleAction {
    Arm,
    /// Arm without pre-arm checks (`param2 = 2989`). Never a fallback.
    ForceArm,
    Disarm,
    /// Force disarm (`param2 = 21196`), even in flight. See ADR 0005.
    EmergencyStop,
    SetMode {
        custom_mode: u32,
    },
    /// Copter/QuadPlane: GUIDED, then `NAV_TAKEOFF`. Plane: TAKEOFF mode,
    /// which climbs to `TKOFF_ALT` (the altitude here is not used).
    Takeoff {
        alt_rel_m: f32,
    },
    /// Copter LAND, QuadPlane QLAND.
    Land,
    ReturnToLaunch,
    /// Rover/Boat HOLD.
    Hold,
    /// `DO_REPOSITION`, switching to GUIDED.
    FlyTo {
        lat_deg: f64,
        lon_deg: f64,
        alt_rel_m: f32,
    },
    ChangeAltitude {
        alt_rel_m: f32,
    },
    /// Groundspeed (Copter, Rover) or airspeed (Plane).
    ChangeSpeed {
        speed_mps: f32,
    },
    /// Reboot the autopilot. Refused while armed.
    Reboot,
    /// Restart the autopilot into its bootloader, where it stays until it is
    /// flashed or told to start (ADR 0017). Only a flash asks for it, never
    /// the UI by itself. Refused while armed. It goes out on `link`, the USB
    /// link of the board: another vehicle with the same system ID may be
    /// heard on a radio.
    RebootToBootloader {
        link: LinkId,
    },
    /// Stop every Lua script and load all of them again
    /// (`MAV_CMD_SCRIPTING`), so that uploaded ones run. Refused while armed:
    /// scripts may control the vehicle.
    RestartScripts,
    /// `MAV_CMD_MISSION_START`: switch to AUTO and run the mission from its
    /// current item. Only while armed: Copter marks itself "auto-armed" on
    /// this command, so arming later in AUTO would take off at once.
    StartMission,
    /// `MAV_CMD_RUN_PREARM_CHECKS`: the vehicle runs its pre-arm checks now
    /// and sends every failure as a `PreArm:` STATUSTEXT. Never arms.
    /// Refused while armed.
    RunPrearmChecks,
    /// Start a held motor test (`MAV_CMD_DO_MOTOR_TEST`, Copter, disarmed
    /// only; ADR 0010): spin the motor with test-order number `motor` (1 =
    /// motor A) at `throttle_pct` of `MOT_PWM_MIN`…`MOT_PWM_MAX`; with
    /// `count` > 1, that many motors from there on, all together. The core
    /// keeps it alive while the page renews it with
    /// [`Self::MotorTestUpdate`].
    MotorTestHold {
        motor: u8,
        count: u8,
        throttle_pct: f32,
    },
    /// Renew the running hold (at least once a second), perhaps with another
    /// motor or throttle. Never starts a test: without a running hold it is
    /// refused ([`ActionUnavailable::MotorTestEnded`]).
    MotorTestUpdate {
        motor: u8,
        count: u8,
        throttle_pct: f32,
    },
    /// End the hold. Sends nothing when none is running.
    MotorTestStop,
    /// Start the six-position accelerometer calibration
    /// (`MAV_CMD_PREFLIGHT_CALIBRATION`, disarmed only; ADR 0012). The
    /// vehicle then asks for one pose after another. It has no command to
    /// cancel: only a reboot ends it early.
    StartAccelCalibration,
    /// The vehicle lies in the pose it asked for and is still.
    ConfirmAccelPose {
        pose: AccelPose,
    },
    /// Take the vehicle's attitude now as level (`AHRS_TRIM_X/Y`), stored at
    /// once. Disarmed only.
    CalibrateLevel,
    /// Calibrate every compass in use (`MAV_CMD_DO_START_MAG_CAL`, disarmed
    /// only), storing nothing until [`Self::SaveCompassCalibration`].
    StartCompassCalibration,
    /// Store the result of every compass that succeeded; one that failed
    /// keeps its old calibration.
    SaveCompassCalibration,
    /// Stop the compass calibration, or drop its result.
    CancelCompassCalibration,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct ActionRequest {
    pub system_id: u8,
    pub action: VehicleAction,
}

/// `MAV_RESULT` values other than accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CommandRejection {
    TemporarilyRejected,
    Denied,
    Unsupported,
    Failed,
    Cancelled,
    CommandLongOnly,
    CommandIntOnly,
    UnsupportedFrame,
    NotInControl,
}

/// Why the GCS did not send an action at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ActionUnavailable {
    NoVehicle,
    /// The vehicle is not heard on any link.
    NoLink,
    /// A replayed log cannot take commands.
    Replay,
    NotArmed,
    /// Refused while armed (reboot).
    Armed,
    /// This vehicle type has no such action.
    NotSupported,
    /// The action needs a position the vehicle has not reported yet.
    NoPosition,
    /// A value of the action is outside what the GCS allows.
    OutOfRange,
    /// A motor test is still running; stop it first.
    MotorTestRunning,
    /// The motor test to renew is over (the vehicle or the core ended it).
    MotorTestEnded,
    /// A motor test runs only while the app's window is the one in front
    /// (ADR 0033).
    NotInFront,
    /// A sensor calibration is running.
    Calibrating,
    /// The vehicle does not wait for this calibration step (any more).
    CalibrationMoved,
}

/// How an action ended. For multi-step actions, a failure names the step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ActionResult {
    Accepted,
    Rejected {
        /// MAVLink command name without the `MAV_CMD_` prefix.
        command: String,
        result: CommandRejection,
    },
    TimedOut {
        command: String,
    },
    Unavailable {
        reason: ActionUnavailable,
    },
}
