//! Vehicles discovered from autopilot heartbeats.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::calibration::VehicleCalibration;
use crate::file::FileTransfer;
use crate::link::LinkId;
use crate::log::LogTransfer;
use crate::mission::MissionTransfer;
use crate::param::ParamTransfer;
use crate::telemetry::VehicleTelemetry;

/// Broad vehicle family, which decides mode names, actions and wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum VehicleClass {
    Copter,
    Plane,
    /// A Plane with `Q_ENABLE = 1` (or reporting a `MAV_TYPE_VTOL_*` type).
    QuadPlane,
    Rover,
    Boat,
    Sub,
    Other,
}

/// `HEARTBEAT.system_status` (`MAV_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SystemStatus {
    Uninit,
    Boot,
    Calibrating,
    Standby,
    Active,
    Critical,
    Emergency,
    Poweroff,
    FlightTermination,
}

/// Another MAVLink component of the same system (gimbal, camera, companion
/// computer, …). Peripherals never drive the vehicle's state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct PeripheralInfo {
    pub component_id: u8,
    /// `MAV_TYPE` number from its heartbeat.
    pub mav_type: u32,
    pub heartbeat_age_ms: u32,
}

/// Live view of one vehicle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct VehicleInfo {
    pub system_id: u8,
    /// Component id of the autopilot (usually 1).
    pub component_id: u8,
    pub class: VehicleClass,
    /// `MAV_TYPE` number from the heartbeat.
    pub mav_type: u32,
    pub armed: bool,
    /// ArduPilot flight mode number (`HEARTBEAT.custom_mode`).
    pub custom_mode: u32,
    /// Mode name from our ArduPilot tables; `None` if the number is unknown.
    pub mode_name: Option<String>,
    pub system_status: Option<SystemStatus>,
    /// Milliseconds since the last autopilot heartbeat on any link.
    pub heartbeat_age_ms: u32,
    /// True when no heartbeat arrived within the link-lost timeout.
    pub stale: bool,
    /// Links the vehicle is currently heard on.
    pub links: Vec<LinkId>,
    /// From `AUTOPILOT_VERSION`, e.g. "4.6.2"; `None` until received.
    pub firmware_version: Option<String>,
    /// ArduPilot's number of the board (`APJ_BOARD_ID`), the one firmware
    /// files carry. `None` until received, and in the simulator.
    pub board_id: Option<u32>,
    /// The flight controller's own serial number as hex digits, the same after
    /// every restart. `None` until received, or when the board sends none.
    pub unique_id: Option<String>,
    pub peripherals: Vec<PeripheralInfo>,
    pub telemetry: VehicleTelemetry,
    /// The mission, fence or rally transfer running with this vehicle.
    pub mission_transfer: Option<MissionTransfer>,
    /// The parameter download running with this vehicle.
    pub param_transfer: Option<ParamTransfer>,
    /// The log list or download running with this vehicle.
    pub log_transfer: Option<LogTransfer>,
    /// The file request running with this vehicle.
    pub file_transfer: Option<FileTransfer>,
    /// Revision of the parameter list held for this vehicle; `None` until
    /// one was downloaded. Changes whenever a value in it changes.
    pub param_revision: Option<u32>,
    /// Reboots seen since the vehicle was first heard. The parameter list held
    /// may be out of date after one: a driver's own parameters exist only once
    /// it was started.
    pub reboots: u32,
    /// The vehicle booted moments ago and may still correct parameters while
    /// it starts, so a list read now can hold values that are not in use.
    pub starting: bool,
    /// Heard again after a silence, and its clock hasn't told yet whether it
    /// restarted meanwhile: what was read from it before may no longer be true.
    pub restart_unknown: bool,
    /// Sensor calibrations running or ended since the vehicle's last boot.
    pub calibration: VehicleCalibration,
}

/// Notable conditions the UI should surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GcsWarning {
    /// Another ground station sends heartbeats with our system id on a link;
    /// ArduPilot cannot tell the two apart (`SYSID_MYGCS`).
    DuplicateGcsSystemId { link: LinkId, system_id: u8 },
    /// The vehicle rejected or ignored our telemetry rate requests and the
    /// legacy `REQUEST_DATA_STREAM` fallback is in use.
    StreamRatesFallback { link: LinkId, system_id: u8 },
}
