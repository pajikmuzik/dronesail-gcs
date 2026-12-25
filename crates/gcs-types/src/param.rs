//! Vehicle parameters as ArduPilot reports them, and how a download ended.
//!
//! ArduPilot sends every parameter value as a `float` (`PARAM_VALUE`, "C cast"
//! encoding, `MAV_PROTOCOL_CAPABILITY_PARAM_ENCODE_C_CAST`) and stores it as one
//! of four types (`ap_var_type` in `libraries/AP_Param/AP_Param.h`).

use serde::{Deserialize, Serialize};
use specta::Type;

/// How the vehicle stores a parameter. ArduPilot only uses these four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    Int8,
    Int16,
    Int32,
    Float,
}

impl ParamType {
    pub fn is_integer(self) -> bool {
        !matches!(self, Self::Float)
    }
}

/// One parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Param {
    /// Up to 16 characters, e.g. `ATC_RAT_RLL_P`.
    pub name: String,
    /// The value. A `Float` parameter carries the shortest decimal that
    /// reads back as the same 32-bit float (0.1, not 0.10000000149).
    pub value: f64,
    pub param_type: ParamType,
    /// The vehicle's index for the parameter (`PARAM_VALUE.param_index`).
    pub index: u16,
    /// The firmware default; `None` when the vehicle did not say (a download
    /// without defaults, or older firmware).
    pub default_value: Option<f64>,
}

/// How the list was downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ParamSource {
    /// MAVLink FTP, file `@PARAM/param.pck`.
    Ftp,
    /// `PARAM_REQUEST_LIST`, one `PARAM_VALUE` per parameter.
    List,
}

/// A vehicle's parameters as last downloaded, kept up to date with the
/// values the vehicle announces later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ParamList {
    pub system_id: u8,
    /// In the vehicle's index order.
    pub params: Vec<Param>,
    pub source: ParamSource,
    /// True when the vehicle sent the firmware defaults with the list.
    pub has_defaults: bool,
    /// Grows whenever a value in the list changes; matches
    /// [`crate::VehicleInfo::param_revision`].
    pub revision: u32,
    /// How long the download took.
    pub duration_ms: u32,
}

/// Why a parameter request did not succeed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParamError {
    NoVehicle,
    /// The vehicle is not heard on any link.
    NoLink,
    /// A replayed log cannot be asked for parameters.
    Replay,
    /// A download from this vehicle is already running.
    Busy,
    /// No list has been downloaded from this vehicle yet.
    NotLoaded,
    /// The vehicle stopped answering. `received` of `total` parameters had
    /// arrived; `total` is `None` when the vehicle never said.
    TimedOut {
        received: u32,
        total: Option<u32>,
    },
    /// The link carrying the download closed or failed.
    LinkLost,
    Cancelled,
    /// A write: the vehicle has no parameter of that name.
    UnknownParam,
    /// A write: the value cannot be stored in the parameter's type.
    InvalidValue {
        reason: InvalidValue,
    },
    /// A write: the vehicle refused it (`PARAM_ERROR`, e.g. a parameter
    /// that may not be set over MAVLink).
    Denied,
    /// A write: the vehicle answered with another value than the one sent,
    /// and kept that one.
    Rejected {
        value: f64,
    },
    /// A write: the vehicle never confirmed the value.
    NoReply,
    /// A write without the hold: the vehicle is armed now, and doesn't have
    /// the new value.
    Armed,
}

/// Why a value cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InvalidValue {
    /// NaN or infinite.
    NotFinite,
    /// An integer parameter got a fraction.
    NotInteger,
    /// Outside what the parameter's type can hold.
    OutOfTypeRange { min: f64, max: f64 },
    /// A whole number the float `param_value` of `PARAM_SET` cannot carry
    /// exactly (beyond ±2^24 in an `INT32`). ArduPilot reads the value with a
    /// C cast, so the vehicle would store the rounded number.
    NotExact,
}

impl ParamType {
    /// The smallest and largest value the type holds.
    pub fn limits(self) -> (f64, f64) {
        match self {
            Self::Int8 => (f64::from(i8::MIN), f64::from(i8::MAX)),
            Self::Int16 => (f64::from(i16::MIN), f64::from(i16::MAX)),
            Self::Int32 => (f64::from(i32::MIN), f64::from(i32::MAX)),
            Self::Float => (f64::from(f32::MIN), f64::from(f32::MAX)),
        }
    }

    /// Checks that `value` can be stored as this type.
    pub fn check(self, value: f64) -> Result<(), InvalidValue> {
        if !value.is_finite() {
            return Err(InvalidValue::NotFinite);
        }
        if self.is_integer() && value.fract() != 0.0 {
            return Err(InvalidValue::NotInteger);
        }
        let (min, max) = self.limits();
        if value < min || value > max {
            return Err(InvalidValue::OutOfTypeRange { min, max });
        }
        if self.is_integer() && f64::from(value as f32) != value {
            return Err(InvalidValue::NotExact);
        }
        Ok(())
    }
}

/// How a parameter write ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ParamSetResult {
    /// The vehicle stored and echoed the value; `param` is the updated entry.
    Done {
        param: Param,
    },
    Failed {
        error: ParamError,
    },
}

/// How a parameter request ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ParamResult {
    Done { list: ParamList },
    Failed { error: ParamError },
}

/// What a running download is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ParamStage {
    /// Reading `@PARAM/param.pck` over FTP; counts are bytes.
    Ftp,
    /// Receiving `PARAM_VALUE`s; counts are parameters.
    List,
}

/// Progress of the download running with a vehicle, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ParamTransfer {
    pub stage: ParamStage,
    pub done: u32,
    /// `None` until known. Over FTP it is the vehicle's estimate of the file
    /// size, so `done` may pass it.
    pub total: Option<u32>,
}

/// One `NAME,VALUE` line of a `.param` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ParamFileEntry {
    pub name: String,
    pub value: f64,
}

/// A `.param` file the pilot opened to compare with the vehicle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ParamFile {
    pub file_name: String,
    /// In file order; a name given twice keeps its last value.
    pub entries: Vec<ParamFileEntry>,
    /// 1-based numbers of lines that are neither a comment nor a parameter.
    pub skipped_lines: Vec<u32>,
}

/// How opening a `.param` file ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ParamImport {
    Loaded { file: ParamFile },
    Cancelled,
    Failed { error: String },
}
