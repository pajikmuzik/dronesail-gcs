//! ArduPilot's OSD parameter menus (screens 5 and 6): nine lines each, every
//! line showing one parameter the pilot can change with the RC sticks.

use serde::{Deserialize, Serialize};
use specta::Type;

/// How a menu line shows its value (`OSD_PARAM_CONFIG_TYPE`): as a number, or
/// with one of the name lists built into the firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OsdMenuKind {
    /// A number between the line's own minimum and maximum.
    Number,
    SerialProtocol,
    ServoFunction,
    AuxFunction,
    FlightMode,
    /// Copter: `FS_OPTIONS`; Plane: battery failsafe actions.
    FailsafeAction,
    /// Copter: battery failsafe actions; Plane: short failsafe actions.
    FailsafeAction1,
    /// Copter: throttle failsafe actions; Plane: long failsafe actions.
    FailsafeAction2,
}

/// One line of a parameter menu, as the vehicle reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct OsdMenuLine {
    /// The parameter the line changes.
    pub param: String,
    pub kind: OsdMenuKind,
    pub min: f64,
    pub max: f64,
    /// How much one stick movement changes the value. 0 when writing asks
    /// the vehicle to choose the range and step itself.
    pub increment: f64,
}

/// What to do with a menu screen.
#[derive(Debug, Clone, PartialEq)]
pub enum OsdMenuOp {
    /// Read all nine lines.
    Read,
    /// Put a parameter on line `line` (1–9), then read the line back.
    /// `held`: the pilot held the button, as an armed vehicle needs (ADR 0028).
    Set { line: u8, to: OsdMenuLine, held: bool },
}

/// Why a menu request failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OsdMenuError {
    NoVehicle,
    NoLink,
    /// The link is a replayed log.
    Replay,
    /// Another menu request, parameter write or download is running.
    Busy,
    LinkLost,
    /// The vehicle never answered; firmware without the menus ignores the request.
    NoReply,
    /// The vehicle has no menu on that screen.
    NoSuchScreen,
    /// A write: the vehicle has no parameter of that name.
    UnknownParam,
    /// A write: the line or its values cannot be sent.
    Invalid,
    /// A write without the hold: the vehicle is armed now.
    Armed,
    /// A write: the range the vehicle chose cannot be used (it guesses a
    /// step below 0 for a negative value). The line shows it until changed.
    NoRange {
        line: OsdMenuLine,
    },
    /// A write: the line reads back differently from what was sent.
    NotKept {
        line: Option<OsdMenuLine>,
    },
}

/// How a menu request ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum OsdMenuResult {
    /// All nine lines after a read, the one line after a write; `None` for a
    /// line that holds no parameter.
    Done {
        lines: Vec<Option<OsdMenuLine>>,
    },
    Failed {
        error: OsdMenuError,
    },
}
