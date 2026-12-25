//! Offline maps (ADR 0019): the areas the user downloaded, and a download.

use serde::{Deserialize, Serialize};
use specta::Type;

/// A rectangle on the map. It never crosses the 180° meridian.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct MapBounds {
    pub west_deg: f64,
    pub south_deg: f64,
    pub east_deg: f64,
    pub north_deg: f64,
}

/// A downloaded area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct MapArea {
    pub id: String,
    pub name: String,
    pub bounds: MapBounds,
    /// Size on the disk.
    pub bytes: f64,
    pub downloaded_unix_s: f64,
}

/// What a download of an area would take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct MapAreaEstimate {
    pub bytes: f64,
    /// Free space on the disk the maps go to; `None` when it cannot be read.
    pub free_bytes: Option<f64>,
    /// Why this area cannot be downloaded, although its size is known.
    pub problem: Option<MapAreaError>,
}

/// Why an area could not be measured, downloaded or deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MapAreaError {
    /// Not a rectangle within the map.
    BadArea,
    /// `max_bytes` is the limit for one area.
    TooLarge {
        max_bytes: f64,
    },
    /// The publisher's file has no tiles there (the map of another country).
    Empty,
    NotEnoughSpace {
        needed_bytes: f64,
        free_bytes: f64,
    },
    Network {
        message: String,
    },
    /// The publisher's file is not a map this app can use.
    BadSource {
        message: String,
    },
    /// The publisher replaced the map while it was read.
    SourceChanged,
    /// Reading or writing on this computer failed.
    File {
        message: String,
    },
    /// Another area is being downloaded.
    Busy,
    /// There is no such area (any more).
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum MapEstimateResult {
    Done { estimate: MapAreaEstimate },
    Failed { error: MapAreaError },
}

/// The download as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MapDownload {
    Idle,
    Running {
        name: String,
        done_bytes: f64,
        /// `None` until the publisher's directory was read.
        total_bytes: Option<f64>,
    },
    Done {
        name: String,
    },
    Cancelled {
        name: String,
    },
    Failed {
        name: String,
        error: MapAreaError,
    },
}

/// Everything about offline maps, sent whenever any of it changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct OfflineMaps {
    /// Newest first.
    pub areas: Vec<MapArea>,
    /// Counts changes to `areas`, so the map knows when to ask again.
    pub revision: u32,
    pub download: MapDownload,
}
