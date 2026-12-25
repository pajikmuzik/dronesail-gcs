//! Offline vector maps for DroneSail GCS (ADR 0019).
//!
//! The publisher's map is one large PMTiles file on a web server. An area is
//! cut out of it by reading only the byte ranges its tiles are in, and is
//! kept as a small PMTiles file of its own.
//!
//! * [`area`] turns a rectangle into the tiles it needs.
//! * [`remote`] finds those tiles in the publisher's file and downloads them.
//! * [`library`] keeps the downloaded areas and the built-in world overview,
//!   and answers the map's tile requests from them.
//!
//! Nothing here knows Tauri or HTTP: the caller brings a [`remote::Source`].

pub mod area;
pub mod library;
pub mod remote;

#[cfg(any(test, feature = "fake"))]
pub mod fake;

use gcs_types::MapAreaError;

/// Why work on an area ended early.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MapError {
    #[error("not a rectangle within the map")]
    BadArea,
    #[error("the area is too large")]
    TooLarge,
    #[error("the map has nothing in this area")]
    Empty,
    #[error("{needed_bytes} bytes needed, {free_bytes} free")]
    NotEnoughSpace { needed_bytes: u64, free_bytes: u64 },
    #[error("network: {0}")]
    Network(String),
    #[error("not a usable map: {0}")]
    BadSource(String),
    #[error("the map was replaced while it was read")]
    SourceChanged,
    #[error("file: {0}")]
    File(String),
    #[error("no such area")]
    NotFound,
}

impl MapError {
    fn file(error: impl std::fmt::Display) -> Self {
        Self::File(error.to_string())
    }

    fn bad_source(error: impl std::fmt::Display) -> Self {
        Self::BadSource(error.to_string())
    }
}

impl From<MapError> for MapAreaError {
    fn from(error: MapError) -> Self {
        match error {
            MapError::BadArea => Self::BadArea,
            MapError::TooLarge => Self::TooLarge {
                max_bytes: area::MAX_AREA_BYTES as f64,
            },
            MapError::NotEnoughSpace {
                needed_bytes,
                free_bytes,
            } => Self::NotEnoughSpace {
                needed_bytes: needed_bytes as f64,
                free_bytes: free_bytes as f64,
            },
            MapError::Empty => Self::Empty,
            MapError::Network(message) => Self::Network { message },
            MapError::BadSource(message) => Self::BadSource { message },
            MapError::SourceChanged => Self::SourceChanged,
            MapError::File(message) => Self::File { message },
            MapError::NotFound => Self::NotFound,
        }
    }
}
