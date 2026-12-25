//! Typed telemetry topics, one struct per topic.
//!
//! Every topic carries `age_ms`: milliseconds between its last update and the
//! moment the snapshot was taken, so the UI can style stale data. A topic that
//! never arrived is `None`. MAVLink "unknown" sentinels (`UINT16_MAX`, `-1`,
//! RSSI 255, …) are mapped to `None` by the aggregator in `gcs-core`.

use serde::{Deserialize, Serialize};
use specta::Type;

/// `ATTITUDE`: Euler angles of the vehicle body.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Attitude {
    pub roll_rad: f32,
    pub pitch_rad: f32,
    /// −π…π, 0 = north.
    pub yaw_rad: f32,
    pub rollspeed_radps: f32,
    pub pitchspeed_radps: f32,
    pub yawspeed_radps: f32,
    pub age_ms: u32,
}

/// `GLOBAL_POSITION_INT`: the autopilot's fused position estimate.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct GlobalPosition {
    /// With `lon_deg` and `alt_msl_m`: `None` until the autopilot knows where it is.
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub alt_msl_m: Option<f32>,
    /// Above home.
    pub alt_rel_m: f32,
    pub vel_north_mps: f32,
    pub vel_east_mps: f32,
    /// Positive down (NED).
    pub vel_down_mps: f32,
    /// 0…360; `None` when the autopilot does not know it.
    pub heading_deg: Option<f32>,
    pub age_ms: u32,
}

/// `VFR_HUD`: the values a HUD shows.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Vfr {
    pub airspeed_mps: f32,
    pub groundspeed_mps: f32,
    pub alt_msl_m: f32,
    /// Positive up.
    pub climb_mps: f32,
    /// 0…360.
    pub heading_deg: f32,
    pub throttle_pct: u16,
    pub age_ms: u32,
}

/// `GPS_FIX_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum GpsFix {
    #[default]
    NoGps,
    NoFix,
    Fix2d,
    Fix3d,
    Dgps,
    RtkFloat,
    RtkFixed,
    Static,
    Ppp,
}

/// One GPS receiver: `GPS_RAW_INT` (first GPS) or `GPS2_RAW` (second).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Gps {
    pub fix: GpsFix,
    pub satellites: Option<u8>,
    pub hdop: Option<f32>,
    pub vdop: Option<f32>,
    pub h_acc_m: Option<f32>,
    pub v_acc_m: Option<f32>,
    /// The receiver's own position, `None` without at least a 2D fix (the
    /// fields are not meaningful then).
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    /// `None` without a 3D fix.
    pub alt_msl_m: Option<f32>,
    pub groundspeed_mps: Option<f32>,
    /// Course over ground, 0…360.
    pub course_deg: Option<f32>,
    pub age_ms: u32,
}

/// One inertial sensor (accelerometer and gyro of the same index), from
/// `RAW_IMU` (index 0), `SCALED_IMU2` (1) and `SCALED_IMU3` (2).
///
/// ArduPilot fills these from the calibrated sensor values in milli-g and
/// mrad/s (`GCS_MAVLINK::send_raw_imu` / `send_scaled_imu`), not raw ADC
/// counts, despite the `RAW_IMU` name.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Imu {
    pub index: u8,
    /// Body frame x, y, z. `None` when the vehicle has no accelerometer at
    /// this index (ArduPilot then sends zeros).
    pub accel_mps2: Option<[f32; 3]>,
    /// Body frame x, y, z. Not optional: a still gyro reads exactly zero
    /// in SITL, so zeros can't be told apart from a missing gyro (the IMU
    /// entry itself is left out when accelerometer and gyro are both zero).
    pub gyro_radps: [f32; 3],
    /// `None` when not reported (ArduPilot sends 0 then, so a sensor at
    /// exactly 0.00 °C also reads as unknown).
    pub temperature_c: Option<f32>,
    pub age_ms: u32,
}

/// One compass, from the magnetometer fields of the same messages as
/// [`Imu`]: compass 0 in `RAW_IMU`, 1 in `SCALED_IMU2`, 2 in `SCALED_IMU3`.
/// Only present while ArduPilot reports a compass at that index (it sends
/// zeros otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Compass {
    pub index: u8,
    /// Calibrated field in body frame x, y, z, in microtesla (ArduPilot
    /// sends milligauss; 1 mG = 0.1 µT).
    pub field_ut: [f32; 3],
    pub age_ms: u32,
}

/// The main battery: `SYS_STATUS` plus `BATTERY_STATUS` with id 0.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Battery {
    pub voltage_v: Option<f32>,
    pub current_a: Option<f32>,
    pub remaining_pct: Option<u8>,
    pub consumed_mah: Option<f32>,
    pub temperature_c: Option<f32>,
    pub age_ms: u32,
}

/// One `MAV_SYS_STATUS_SENSOR` bit the vehicle reports as present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SensorHealth {
    /// Flag name without the `MAV_SYS_STATUS_SENSOR_` or `MAV_SYS_STATUS_`
    /// prefix, e.g. `"3D_MAG"`, `"GPS"`, `"LOGGING"`.
    pub name: String,
    pub enabled: bool,
    /// Only meaningful when enabled.
    pub healthy: bool,
}

/// ArduPilot's own pre-arm result, from the `MAV_SYS_STATUS_PREARM_CHECK`
/// bit of `SYS_STATUS` (`GCS::update_sensor_status_flags`): present whenever
/// arming support is built in, enabled when any arming check is enabled,
/// healthy while armed or while the checks pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PrearmState {
    Passing,
    Failing,
    /// Every arming check is turned off (`ARMING_SKIPCHK` / `ARMING_CHECK`).
    ChecksDisabled,
}

/// `SYS_STATUS` health summary.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct SystemHealth {
    /// Main loop load, 0…100 %.
    pub load_pct: f32,
    /// Sensors that are present and enabled but reported unhealthy, by
    /// [`SensorHealth::name`]. The pre-arm bit is not a sensor and is
    /// reported in [`SystemHealth::prearm`] instead.
    pub unhealthy: Vec<String>,
    /// Every present sensor bit except the pre-arm bit, in bit order.
    pub sensors: Vec<SensorHealth>,
    /// `None` when the vehicle does not report the pre-arm bit.
    pub prearm: Option<PrearmState>,
    pub age_ms: u32,
}

/// `EKF_STATUS_REPORT` flags (`EKF_STATUS_FLAGS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
pub struct EkfFlags {
    pub attitude: bool,
    pub velocity_horiz: bool,
    pub velocity_vert: bool,
    pub pos_horiz_rel: bool,
    pub pos_horiz_abs: bool,
    pub pos_vert_abs: bool,
    pub pos_vert_agl: bool,
    pub const_pos_mode: bool,
    pub pred_pos_horiz_rel: bool,
    pub pred_pos_horiz_abs: bool,
    pub uninitialized: bool,
    pub gps_glitching: bool,
}

/// Overall EKF state, judged like Mission Planner's EKF indicator: a
/// variance of 0.5 or more is a warning, 0.8 or more is bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EkfState {
    #[default]
    Ok,
    Warn,
    Bad,
}

/// `EKF_STATUS_REPORT`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Ekf {
    pub flags: EkfFlags,
    pub velocity_variance: f32,
    pub pos_horiz_variance: f32,
    pub pos_vert_variance: f32,
    pub compass_variance: f32,
    pub terrain_alt_variance: f32,
    pub state: EkfState,
    pub age_ms: u32,
}

/// `RC_CHANNELS`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct RcInput {
    /// The channels in µs: as many as `chancount` says, or those that arrive
    /// over MAVLink, which ArduPilot sends with a count of 0.
    pub channels_us: Vec<u16>,
    /// 0…100 %; `None` when the receiver does not report RSSI.
    pub rssi_pct: Option<u8>,
    /// The channels arrive over MAVLink and the signal is not reported. After
    /// the radio is lost ArduPilot repeats the last values, and nothing in the
    /// message tells: they may be old although the message is fresh.
    pub maybe_old: bool,
    pub age_ms: u32,
}

/// `SERVO_OUTPUT_RAW` (port 0): what the autopilot drives on outputs 1–16.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct ServoOutputs {
    /// Outputs 1–16 in µs; `None` for an output the autopilot does not
    /// drive (ArduPilot sends 0 for it).
    pub outputs_us: Vec<Option<u16>>,
    pub age_ms: u32,
}

/// Messages only some pages show, asked for while such a page is open
/// (see `set_page_streams`) so they cost no link bandwidth in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum StreamGroup {
    /// IMUs with their compasses, and the second GPS (Sensors pages).
    Sensors,
    /// Servo outputs (Flight Controller › Motors).
    Outputs,
    /// Rangefinders and the optical flow sensor (their Sensors pages).
    Ranging,
    /// Compass calibration progress and results (Sensors › Compass). The core
    /// also keeps these coming itself while a calibration runs.
    Calibration,
}

/// One rangefinder, from `DISTANCE_SENSOR`. Present only while the sensor
/// gives data: ArduPilot sends nothing for one that is not connected.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Rangefinder {
    /// 0 for the sensor set up as `RNGFND1_*`.
    pub index: u8,
    /// The measured distance; it may lie outside the range below, and then
    /// the vehicle does not use it.
    pub distance_m: f32,
    pub min_m: f32,
    pub max_m: f32,
    /// `MAV_SENSOR_ORIENTATION`, the same numbers as `RNGFNDn_ORIENT`
    /// (25 = down).
    pub orientation: u8,
    /// Signal quality; `None` when the sensor does not report one.
    pub quality_pct: Option<u8>,
    /// The sensor says its own signal is no good.
    pub signal_invalid: bool,
    pub age_ms: u32,
}

/// The optical flow sensor, from `OPTICAL_FLOW`. Present only while the
/// sensor is healthy: ArduPilot sends nothing otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct OpticalFlow {
    /// Angular rate the sensor sees, about its x and y axes.
    pub flow_radps: [f32; 2],
    /// The same without the vehicle's own rotation: what is left is movement
    /// over the ground.
    pub compensated_radps: [f32; 2],
    /// 0 (nothing to follow) to 255.
    pub quality: u8,
    /// Height above ground as the vehicle estimates it.
    pub ground_distance_m: Option<f32>,
    pub age_ms: u32,
}

/// `HOME_POSITION`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Home {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_msl_m: f32,
    pub age_ms: u32,
}

/// `MISSION_CURRENT`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct MissionProgress {
    pub seq: u16,
    /// Mission items without home (MAVLink definition; ArduPilot sends
    /// `num_commands - 1`). `None` when unknown: 0 means "not supported" in
    /// the definition, and ArduPilot also sends 0 for a home-only mission,
    /// so 0 can't be told apart from a missing field.
    pub total: Option<u16>,
    pub age_ms: u32,
}

/// `NAV_CONTROLLER_OUTPUT`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct NavController {
    pub wp_dist_m: f32,
    pub target_bearing_deg: f32,
    pub nav_bearing_deg: f32,
    pub alt_error_m: f32,
    pub airspeed_error_mps: f32,
    pub xtrack_error_m: f32,
    pub age_ms: u32,
}

/// `VIBRATION`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Vibration {
    pub x_mps2: f32,
    pub y_mps2: f32,
    pub z_mps2: f32,
    /// Accelerometer clipping events since boot, per IMU.
    pub clipping: [u32; 3],
    pub age_ms: u32,
}

/// `WIND` (ArduPilot dialect).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Wind {
    /// Direction the wind comes from, 0…360.
    pub direction_deg: f32,
    pub speed_mps: f32,
    pub speed_z_mps: f32,
    pub age_ms: u32,
}

/// `TERRAIN_REPORT`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Terrain {
    pub terrain_alt_msl_m: f32,
    pub height_above_terrain_m: f32,
    pub pending_tiles: u16,
    pub loaded_tiles: u16,
    pub age_ms: u32,
}

/// `POWER_STATUS`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct Power {
    pub board_v: Option<f32>,
    pub servo_v: Option<f32>,
    pub age_ms: u32,
}

/// Where the GCS last sent the vehicle in GUIDED. Cleared when the vehicle
/// leaves GUIDED.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct GuidedTarget {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_rel_m: f32,
}

/// Everything known about one vehicle's state. Published with the
/// [`crate::GcsSnapshot`] a few times per second.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct VehicleTelemetry {
    pub attitude: Option<Attitude>,
    pub position: Option<GlobalPosition>,
    pub vfr: Option<Vfr>,
    pub gps: Option<Gps>,
    pub battery: Option<Battery>,
    pub health: Option<SystemHealth>,
    pub ekf: Option<Ekf>,
    pub rc: Option<RcInput>,
    pub home: Option<Home>,
    pub mission: Option<MissionProgress>,
    pub nav: Option<NavController>,
    pub vibration: Option<Vibration>,
    pub wind: Option<Wind>,
    pub terrain: Option<Terrain>,
    pub power: Option<Power>,
    pub guided_target: Option<GuidedTarget>,
    /// The second GPS, while the vehicle sends `GPS2_RAW`.
    pub gps2: Option<Gps>,
    /// Inertial sensors by index. These and [`Self::compasses`] arrive only
    /// while a sensor page asks for them ([`StreamGroup::Sensors`]).
    pub imus: Vec<Imu>,
    pub compasses: Vec<Compass>,
    /// Servo outputs, while the Motors page asks for them ([`StreamGroup::Outputs`]).
    pub servo: Option<ServoOutputs>,
    /// Rangefinders by index. These and [`Self::optical_flow`] arrive only
    /// while their pages ask for them ([`StreamGroup::Ranging`]).
    pub rangefinders: Vec<Rangefinder>,
    pub optical_flow: Option<OpticalFlow>,
}

/// One `ATTITUDE` sample, sent on its own fast stream (up to 30 Hz) for the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct AttitudeSample {
    pub system_id: u8,
    pub roll_rad: f32,
    pub pitch_rad: f32,
    pub yaw_rad: f32,
}

/// `MAV_SEVERITY`, most severe first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Emergency,
    Alert,
    Critical,
    Error,
    Warning,
    Notice,
    Info,
    Debug,
}

/// A `STATUSTEXT` from a vehicle, reassembled from its chunks. Identical
/// texts repeated by the same component are merged: `count` goes up and
/// `last_unix_ms` moves, so a repeat is never silently dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct StatusMessage {
    /// Unique per GCS session; an updated (repeated) message keeps its `seq`.
    pub seq: u32,
    pub system_id: u8,
    pub component_id: u8,
    pub severity: Severity,
    pub text: String,
    pub count: u32,
    /// Wall-clock time of the first and of the latest copy (GCS clock).
    pub first_unix_ms: f64,
    pub last_unix_ms: f64,
    /// Vehicle time since boot at the latest copy, if known.
    pub vehicle_boot_ms: Option<u32>,
}

/// A flight mode the UI may offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FlightMode {
    pub number: u32,
    pub name: String,
}
