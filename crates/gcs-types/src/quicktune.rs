//! ArduPilot's QuickTune script for Copter: which one fits, and putting it on
//! the vehicle (ADR 0029).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::FileError;

/// The script that fits a vehicle's firmware.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct QuickTuneScript {
    /// The ArduPilot release it belongs to: "Copter-4.7.3".
    pub release: String,
    /// Where it is downloaded from, to show before the download.
    pub url: String,
    /// The app knows the content of this release's script and takes no other.
    pub known: bool,
    /// The firmware is not a release, so this is the newest script the app knows.
    pub for_development: bool,
}

/// Whether there is a script for a vehicle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuickTuneOffer {
    Script {
        script: QuickTuneScript,
    },
    /// The vehicle has not told its firmware version.
    UnknownFirmware,
    /// Older than the first release whose script the app supports.
    TooOld,
    NotCopter,
}

/// Why the script is not on the vehicle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuickTuneError {
    /// There is none for this vehicle: ask for the offer again.
    NoScript,
    /// ArduPilot has no such release.
    NotPublished,
    Network {
        message: String,
    },
    /// The file is not the script the app expects. Nothing was sent.
    WrongFile,
    /// The vehicle did not take it. `exists`: it holds one already.
    Vehicle {
        error: FileError,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum QuickTuneResult {
    /// On the vehicle and read back. It runs after a restart of the scripts.
    Done,
    Failed {
        error: QuickTuneError,
    },
}
