//! Missions, geofences and rally points as the MAVLink mission protocol
//! carries them (<https://mavlink.io/en/services/mission.html>), and how a
//! transfer ended.
//!
//! All three lists use the same item type. A *mission* list starts with the
//! home position at sequence 0 (ArduPilot replaces it with the real home);
//! fence and rally lists have no home item.

use serde::{Deserialize, Serialize};
use specta::Type;

/// `MAV_MISSION_TYPE`: which of the vehicle's lists a transfer is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MissionType {
    Mission,
    Fence,
    Rally,
}

/// Altitude reference of an item (`MAV_FRAME`). The `*_INT` frames some
/// firmware reports mean the same thing and are folded into these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MissionFrame {
    /// Above mean sea level (`MAV_FRAME_GLOBAL`).
    Amsl,
    /// Above home (`MAV_FRAME_GLOBAL_RELATIVE_ALT`).
    Relative,
    /// Above terrain (`MAV_FRAME_GLOBAL_TERRAIN_ALT`); needs terrain data on
    /// the vehicle.
    Terrain,
    /// No position: params 5–7 are plain numbers (`MAV_FRAME_MISSION`).
    Mission,
}

/// One item of a mission, fence or rally list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct MissionItem {
    /// `MAV_CMD` number, e.g. 16 for `NAV_WAYPOINT`.
    pub command: u16,
    pub frame: MissionFrame,
    /// Params 1–4. `None` is "not set": NaN in a MAVLink message, `null` in a
    /// `.plan` file. An upload sends it as 0 where the vehicle ignores the
    /// param and is refused otherwise ([`MissionError::MissingParam`]).
    pub param1: Option<f32>,
    pub param2: Option<f32>,
    pub param3: Option<f32>,
    pub param4: Option<f32>,
    /// Latitude. In [`MissionFrame::Mission`] items, param 5 unscaled.
    pub lat_deg: f64,
    /// Longitude. In [`MissionFrame::Mission`] items, param 6 unscaled.
    pub lon_deg: f64,
    /// Altitude in the item's frame. In [`MissionFrame::Mission`] items,
    /// param 7.
    pub alt_m: f32,
    pub autocontinue: bool,
}

/// `MAV_MISSION_RESULT` values other than accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MissionRejection {
    Error,
    UnsupportedFrame,
    /// The command, or the whole list type (fence/rally on old firmware).
    Unsupported,
    NoSpace,
    Invalid,
    /// Param `param` (1–7) of an item is out of range.
    InvalidParam {
        param: u8,
    },
    InvalidSequence,
    Denied,
    OperationCancelled,
}

/// Why a transfer did not finish.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MissionError {
    NoVehicle,
    /// The vehicle is not heard on any link.
    NoLink,
    /// A replayed log cannot take part in a transfer.
    Replay,
    /// Another transfer with this vehicle is still running.
    Busy,
    /// Item `seq` has a command number this GCS cannot encode.
    UnknownCommand {
        seq: u16,
        command: u16,
    },
    /// Item `seq` has no value for a param the vehicle acts on. Sent as 0 it
    /// would be a command of its own, e.g. "delay until midnight UTC".
    MissingParam {
        seq: u16,
        /// MAVLink param number, 1–4.
        param: u8,
    },
    /// The vehicle stopped answering. `seq` is the item being transferred,
    /// `None` while waiting for the count or the final acknowledgement.
    TimedOut {
        seq: Option<u16>,
    },
    Rejected {
        result: MissionRejection,
    },
    /// The vehicle refused to clear its mission. ArduPilot does so while it
    /// is armed and flying that mission.
    ClearRefused,
    Cancelled,
    /// The link carrying the transfer closed or failed.
    LinkLost,
    /// The list read back after an upload has a different length.
    VerifyCount {
        uploaded: u16,
        read: u16,
    },
    /// Item `seq` read back after an upload has another command, position or
    /// altitude frame than was sent.
    VerifyItem {
        seq: u16,
    },
}

/// A value the vehicle stored differently from what was uploaded. ArduPilot
/// packs items to save space: it rounds some params, drops params the
/// vehicle type ignores (Copter keeps no acceptance radius) and returns
/// unused ones as 0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct StoredDifference {
    pub seq: u16,
    /// MAVLink param number, 1–7 (5–7 are latitude, longitude and altitude
    /// in items with a position).
    pub param: u8,
    pub sent: Option<f64>,
    pub stored: Option<f64>,
}

/// How a transfer ended. An upload returns the list read back from the
/// vehicle: the same commands, positions and frames as sent, with any params
/// the vehicle stored differently listed in `differences`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum MissionResult {
    Done {
        items: Vec<MissionItem>,
        differences: Vec<StoredDifference>,
    },
    Failed {
        error: MissionError,
    },
}

/// What a running transfer is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TransferStage {
    Upload,
    Download,
    /// Reading the list back after an upload.
    Verify,
}

/// Progress of the transfer running with a vehicle, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MissionTransfer {
    pub mission_type: MissionType,
    pub stage: TransferStage,
    /// Items transferred so far in this stage.
    pub done: u16,
    /// Items in this stage; `None` until a download learns the count.
    pub total: Option<u16>,
}

/// Mission, fence and rally lists read from a file. A list the file does not
/// contain is `None`; an empty list in the file is `Some(vec![])`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct PlanFile {
    /// Starts with the planned home position, like a mission on the vehicle.
    pub mission: Option<Vec<MissionItem>>,
    pub fence: Option<Vec<MissionItem>>,
    pub rally: Option<Vec<MissionItem>>,
}

/// File formats for import and export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PlanFileFormat {
    /// `QGC WPL 110` text, as written by Mission Planner (`.waypoints`).
    /// Holds one list.
    Waypoints,
    /// QGroundControl JSON (`.plan`). Holds the mission, fence and rally.
    QgcPlan,
}

/// The outcome of importing a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum PlanImport {
    /// The pilot closed the dialog.
    Cancelled,
    Loaded {
        /// The file name without its folder, for messages.
        file_name: String,
        plan: PlanFile,
    },
    Failed {
        file_name: String,
        error: PlanFileError,
    },
}

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanFileError {
    /// Not a format we read.
    UnknownFormat,
    /// Line `line` (1-based) could not be parsed.
    BadLine { line: u32 },
    /// The JSON is malformed or misses a required field.
    BadJson { message: String },
    /// An item uses a coordinate frame we do not support.
    UnsupportedFrame { frame: u32 },
    /// The file holds a mix of mission, fence and rally items.
    MixedTypes,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_params_travel_as_null() {
        let item = MissionItem {
            command: 16,
            frame: MissionFrame::Relative,
            param1: Some(0.0),
            param2: None,
            param3: None,
            param4: None,
            lat_deg: 47.2,
            lon_deg: 8.6,
            alt_m: 30.0,
            autocontinue: true,
        };
        let json = serde_json::to_value(&item).expect("serialise");
        assert_eq!(json["param2"], serde_json::Value::Null);
        assert_eq!(json["frame"], "relative");
        let back: MissionItem = serde_json::from_value(json).expect("deserialise");
        assert_eq!(back, item);
    }

    #[test]
    fn errors_are_tagged() {
        let e = MissionError::Rejected {
            result: MissionRejection::InvalidParam { param: 3 },
        };
        let json = serde_json::to_value(&e).expect("serialise");
        assert_eq!(json["kind"], "rejected");
        assert_eq!(json["result"]["kind"], "invalid_param");
        assert_eq!(json["result"]["param"], 3);
    }
}
