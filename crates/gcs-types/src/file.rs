//! Files on the vehicle, read and changed over MAVLink FTP (ADR 0016).

use serde::{Deserialize, Serialize};
use specta::Type;

/// A file or folder on the vehicle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct VehicleFile {
    pub name: String,
    /// With its folder: "/APM/scripts/hello.lua".
    pub path: String,
    pub is_dir: bool,
    /// `None` for a folder, and for status files that are written only when
    /// they are read.
    pub size_bytes: Option<u32>,
    /// Unix seconds; `None` if the vehicle had no clock when it wrote the
    /// file, or its firmware does not tell.
    pub modified_utc_s: Option<u32>,
}

/// What the running file request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FileTask {
    List,
    /// Reads folders with everything inside them.
    Search,
    Download,
    Upload,
    /// Deletes, renames or makes folders.
    Change,
}

/// Progress of the file request running with a vehicle, for the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FileTransfer {
    pub task: FileTask,
    /// The file or folder it works on.
    pub path: String,
    /// Bytes of a transfer, else files.
    pub done: u32,
    /// `None` until known.
    pub total: Option<u32>,
    /// Average since the start; `None` in the first second.
    pub bytes_per_s: Option<f32>,
}

/// Why a file request did not succeed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileError {
    NoVehicle,
    /// The vehicle is not heard on any link.
    NoLink,
    /// A replayed log has no files.
    Replay,
    /// This app already works on files of this vehicle.
    Busy,
    /// Only looking at folders is allowed while armed.
    Armed,
    /// The vehicle serves as many file transfers as it can.
    VehicleBusy,
    /// The vehicle has no MAVLink FTP.
    NoFtp,
    /// Its firmware does not know this request.
    Unsupported,
    NotFound,
    /// A file or folder with this name is already there.
    Exists,
    /// The place can't be written to, such as the vehicle's built-in files.
    ReadOnly,
    /// Not a name for a file on the vehicle.
    BadName,
    /// The name with its folders does not fit into a request.
    PathTooLong,
    TooLarge,
    /// More files or deeper folders than the app reads in one go.
    TooMany,
    /// No space left on the card.
    Full,
    /// The vehicle's file system refused; `code` is its error number.
    Refused {
        code: Option<u8>,
    },
    /// The file on the vehicle is not what was sent. It was removed again.
    Damaged,
    /// The upload is complete, but under this name: it could not take the
    /// place of the old file.
    NotInPlace {
        name: String,
    },
    /// The vehicle stopped answering.
    TimedOut,
    LinkLost,
    Cancelled,
    /// The file could not be written on this computer.
    Disk {
        message: String,
    },
}

/// How reading a folder ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FileListResult {
    Done { files: Vec<VehicleFile> },
    Failed { error: FileError },
}

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FileDownloadResult {
    Done { file_name: String, bytes: u32 },
    Failed { error: FileError },
}

/// Something to delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FileRemoval {
    pub path: String,
    pub is_dir: bool,
}

/// A change to the vehicle's files. Refused while armed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileChange {
    /// Files first, then folders from the deepest up; stops at the first
    /// that fails. A folder that still holds something is not removed.
    Remove {
        items: Vec<FileRemoval>,
    },
    CreateFolder {
        path: String,
    },
    Rename {
        from: String,
        to: String,
    },
}

/// How a change or an upload ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FileChangeResult {
    Done,
    Failed {
        error: FileError,
        /// Items done before it failed.
        done: u32,
    },
}
