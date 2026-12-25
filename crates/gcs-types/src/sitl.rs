//! ArduPilot SITL instances started by the GCS on this computer.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::link::LinkId;

/// Which ArduPilot vehicle to simulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SitlVehicle {
    /// ArduCopter, quad frame (`arducopter --model quad`).
    Copter,
    /// ArduPlane, conventional plane (`arduplane --model plane`).
    Plane,
    /// ArduPlane with `Q_ENABLE=1`, quad VTOL (`arduplane --model quadplane`).
    QuadPlane,
    /// ArduRover, skid/Ackermann rover (`ardurover --model rover`).
    Rover,
}

impl SitlVehicle {
    pub const ALL: [Self; 4] = [Self::Copter, Self::Plane, Self::QuadPlane, Self::Rover];
}

/// What the UI asks for when it starts a simulator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SitlStartRequest {
    pub vehicle: SitlVehicle,
    /// Start from the vehicle's default parameters (SITL `-w`, wipes the
    /// simulated EEPROM). Otherwise parameters from the last run are kept.
    pub wipe_params: bool,
}

/// One running simulator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SitlInstanceInfo {
    /// SITL instance number (`-I`); every port is offset by 10 × instance.
    pub instance: u8,
    pub vehicle: SitlVehicle,
    /// TCP port of SERIAL0, the link the GCS connects to (5760 + 10 × instance).
    pub tcp_port: u16,
    /// The GCS link connected to it; closing that link stops the simulator.
    pub link_id: Option<LinkId>,
}

/// What the simulator launcher can do on this computer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct SitlStatus {
    /// ArduPilot checkout whose SITL build is used, if one was found.
    pub ardupilot_dir: Option<String>,
    /// Vehicles whose SITL binary is built in that checkout.
    pub available: Vec<SitlVehicle>,
    /// Simulators started by this GCS that are still running.
    pub running: Vec<SitlInstanceInfo>,
    /// The last simulator that stopped by itself (crash, bad parameters).
    pub last_exit: Option<SitlExit>,
}

/// A simulator that stopped without being asked to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SitlExit {
    /// Increases with every exit, so the UI reports each one once.
    pub seq: u32,
    pub message: String,
}
