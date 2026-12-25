//! Logs: DataFlash logs on the vehicle, and what a downloaded or recorded
//! log holds (ADR 0015).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::telemetry::Severity;
use crate::vehicle::VehicleClass;

/// One DataFlash log on the vehicle (`LOG_ENTRY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct VehicleLog {
    /// ArduPilot numbers its logs from 1, oldest first.
    pub id: u16,
    /// When the log was written, in Unix seconds; `None` if the vehicle had
    /// no clock (no GPS) at that time.
    pub time_utc_s: Option<u32>,
    pub size_bytes: u32,
}

/// Progress of the log request running with a vehicle, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct LogTransfer {
    /// The log being downloaded; `None` while the list is read.
    pub log_id: Option<u16>,
    /// Bytes of the log, or entries of the list.
    pub done: u32,
    /// `None` until known.
    pub total: Option<u32>,
    /// Average since the download started; `None` in its first second.
    pub bytes_per_s: Option<f32>,
}

/// Why a log request did not succeed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogError {
    NoVehicle,
    /// The vehicle is not heard on any link.
    NoLink,
    /// A replayed log cannot be asked for logs.
    Replay,
    /// This app already lists or downloads logs of this vehicle.
    Busy,
    /// ArduPilot ignores log requests while armed.
    Armed,
    /// The vehicle is sending a log to another ground station.
    VehicleBusy,
    /// The vehicle stopped answering.
    TimedOut {
        done: u32,
        total: Option<u32>,
    },
    LinkLost,
    Cancelled,
    /// The log has no data.
    Empty,
    /// The vehicle can't read part of the log from its card.
    Unreadable,
    /// The link is slow and `LOG_DISARMED` is on: between the small requests a
    /// slow link needs, the vehicle would start one new log after another.
    LogsWhileDisarmed,
    /// The file could not be written on this computer.
    Disk {
        message: String,
    },
}

/// How reading the list of logs ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LogListResult {
    /// Oldest first.
    Done {
        logs: Vec<VehicleLog>,
    },
    Failed {
        error: LogError,
    },
}

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LogDownloadResult {
    Done {
        /// Name of the file in the log folder.
        file_name: String,
        bytes: u32,
        /// The log ended before the size the vehicle had reported.
        shorter: bool,
    },
    Failed {
        error: LogError,
    },
}

// ---- an opened log ---------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LogFormat {
    /// ArduPilot's own log from the vehicle (`.bin`).
    Dataflash,
    /// Telemetry recorded by a ground station (`.tlog`).
    Telemetry,
}

/// What an opened log holds. All times are seconds from its start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LogSummary {
    pub name: String,
    pub format: LogFormat,
    pub size_bytes: u32,
    pub duration_s: f64,
    /// Wall-clock time of the start; `None` if the log does not say.
    pub start_unix_ms: Option<f64>,
    pub vehicle_class: Option<VehicleClass>,
    /// "ArduCopter V4.6.0 (…)"
    pub firmware: Option<String>,
    /// Bytes that belong to no readable message.
    pub damaged_bytes: u32,
    /// Messages with at least one field to plot, by name.
    pub messages: Vec<LogMessage>,
    pub modes: Vec<LogModeSpan>,
    /// When the vehicle was armed; `None` if the log does not say.
    pub armed: Option<Vec<LogSpan>>,
    pub events: Vec<LogEvent>,
    pub track: Vec<LogTrackPoint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LogMessage {
    /// "ATT", or "IMU[1]" for one of several sensors.
    pub name: String,
    pub count: u32,
    pub fields: Vec<LogField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LogField {
    pub name: String,
    /// As the log names it ("deg/s"); `None` if unknown or without a unit.
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct LogSpan {
    pub start_s: f64,
    pub end_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LogModeSpan {
    pub span: LogSpan,
    pub number: u32,
    /// `None` if this app does not know the mode.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LogEvent {
    pub time_s: f64,
    pub what: LogEventKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogEventKind {
    /// A text for the pilot (`MSG`, `STATUSTEXT`).
    Text {
        text: String,
        /// Only telemetry says how serious a text is.
        severity: Option<Severity>,
    },
    /// ArduPilot's `LogEvent` number.
    Event { id: u8 },
    /// ArduPilot's `LogErrorSubsystem` and `LogErrorCode`; code 0 means the
    /// problem has ended.
    Error { subsystem: u8, code: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct LogTrackPoint {
    pub time_s: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    /// Above home.
    pub alt_rel_m: Option<f32>,
    pub yaw_deg: Option<f32>,
}

/// One field to plot or export.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct LogFieldRef {
    pub message: String,
    pub field: String,
}

/// Samples of one field, thinned to the lowest and highest of each slice of
/// time when there are more than asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LogSeries {
    pub field: LogFieldRef,
    pub times_s: Vec<f64>,
    /// `None` where the log has no value: not a number, unknown, or a gap.
    pub values: Vec<Option<f64>>,
    pub thinned: bool,
    /// A pause longer than this is a gap: a value older than this is not the
    /// value of now.
    pub gap_s: f64,
}

/// What a CSV export holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogCsvContent {
    /// The listed fields side by side.
    Fields { fields: Vec<LogFieldRef> },
    /// Every field of one message, texts included.
    Message { message: String },
}
