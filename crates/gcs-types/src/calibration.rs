//! Sensor calibrations that take several steps, as the vehicle reports them.

use serde::{Deserialize, Serialize};
use specta::Type;

/// How the vehicle must lie for one step of the accelerometer calibration
/// (`ACCELCAL_VEHICLE_POS`), in the order ArduPilot asks for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AccelPose {
    Level,
    LeftSide,
    RightSide,
    NoseDown,
    NoseUp,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AccelStage {
    /// Start sent; the vehicle calibrates its gyros first and must not move.
    Starting,
    /// The vehicle waits for the pilot to place it in `pose` and confirm.
    Waiting,
    /// The vehicle measures `pose` and must not move.
    Sampling,
    /// Stored. The vehicle needs a reboot before it arms.
    Succeeded,
    /// Nothing stored, but the vehicle runs without its old calibration
    /// until a reboot or a successful calibration.
    Failed,
    /// Arming ended it. Nothing stored.
    Cancelled,
}

/// The six-position accelerometer calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AccelCalibration {
    pub stage: AccelStage,
    /// Set while waiting and sampling.
    pub pose: Option<AccelPose>,
    /// Since the vehicle last said something about it. While it waits it
    /// repeats its request every second.
    pub age_ms: u32,
}

/// Where the compass calibration as a whole stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompassStage {
    /// Start sent, or at least one compass still collects samples.
    Running,
    /// All done and at least one succeeded; nothing is stored until the
    /// pilot saves.
    Review,
    /// All done, none succeeded. Nothing stored.
    Failed,
    Saved,
    /// Nothing stored, but ArduPilot still wants a reboot before it arms.
    Cancelled,
}

/// `MAG_CAL_STATUS` of one compass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompassCalState {
    Waiting,
    Running,
    Succeeded,
    Failed,
    /// The compass is not mounted the way its orientation says.
    BadOrientation,
    /// The measured field strength does not fit this place on Earth.
    BadRadius,
    /// The offsets are larger than `COMPASS_OFFS_MAX`.
    BadOffsets,
    /// The scale factors are out of range.
    BadScaling,
    /// The samples fit worse than `COMPASS_CAL_FIT` allows.
    BadFit,
}

/// What a finished calibration found for one compass (`MAG_CAL_REPORT`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct CompassCalResult {
    /// Remaining error; lower is better.
    pub fitness_mgauss: f32,
    pub offsets_mgauss: [f32; 3],
    /// `MAV_SENSOR_ORIENTATION` before and as measured. The new one is
    /// stored only for an external compass with `COMPASS_AUTO_ROT` ≥ 2.
    pub old_orientation: u8,
    pub new_orientation: u8,
}

/// One compass in the calibration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct CompassCalStatus {
    /// 0 for compass 1 (the first in ArduPilot's priority order).
    pub index: u8,
    pub state: CompassCalState,
    pub completion_pct: u8,
    /// `None` until this compass is done.
    pub result: Option<CompassCalResult>,
}

/// The compass calibration (`MAV_CMD_DO_START_MAG_CAL`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CompassCalibration {
    pub stage: CompassStage,
    pub compasses: Vec<CompassCalStatus>,
    /// Since the vehicle last reported on it.
    pub age_ms: u32,
}

/// The calibrations of one vehicle: running, or ended since its last boot.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct VehicleCalibration {
    pub accel: Option<AccelCalibration>,
    pub compass: Option<CompassCalibration>,
}
