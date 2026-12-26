//! Updates of the app itself (ADR 0035).

use serde::{Deserialize, Serialize};
use specta::Type;

/// Why the app must not be updated now: it would close in the middle of this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum UpdateBlocker {
    /// A motor may turn in a motor test.
    MotorTest,
    /// A vehicle is armed or being armed, or was when it was last heard.
    Armed,
    Calibration,
    /// A mission, parameters, a log or a file is on its way.
    Transfer,
    /// A vehicle hasn't answered a command yet.
    Command,
    /// A board is being flashed or tried.
    Flashing,
    MapDownload,
}

/// How a new version gets onto this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum UpdateWay {
    /// The app replaces itself.
    InApp,
    /// From the download page: the `.deb`, whose files belong to the system's
    /// package manager, and builds that are not from an installer.
    Page,
    /// macOS runs the app from the disk image or a read-only copy. It has to
    /// be moved to Applications first.
    MoveApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateError {
    /// The server has no release that tells about its version.
    NotPublished,
    /// The release has no file for this system.
    NoPackage,
    /// The file is not the one the developer signed, or not this version.
    /// It was thrown away.
    Signature,
    TooLarge,
    Network {
        message: String,
    },
    /// The new files couldn't be put in place. The old app stays.
    Install {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateStatus {
    /// Not looked for since the app started.
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Downloading {
        version: String,
        done_bytes: f64,
        total_bytes: Option<f64>,
    },
    /// Downloaded, and its signature is right.
    Ready {
        version: String,
    },
    Installing {
        version: String,
    },
    /// In place, but the running app is still the old one: a vehicle became
    /// busy in the meantime.
    Installed {
        version: String,
    },
    Failed {
        error: UpdateError,
    },
}

/// Everything about updates, sent whenever any of it changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub blocker: Option<UpdateBlocker>,
    pub way: UpdateWay,
}
