//! A small publisher's map in memory, for tests.
#![allow(clippy::unwrap_used, clippy::new_without_default)]

use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use bytes::Bytes;
use flate2::Compression as Level;
use flate2::write::GzEncoder;
use gcs_types::MapBounds;
use pmtiles::{Header, PmTilesWriter, TileCoord, TileId, TileType};

use crate::MapError;
use crate::area;
use crate::remote::{ByteRange, Source};

/// About 20 km around Canberra: 625 tiles.
pub const AREA: MapBounds = MapBounds {
    west_deg: 149.02,
    south_deg: -35.37,
    east_deg: 149.24,
    north_deg: -35.19,
};

/// What the fake map has in a tile. Some neighbours share their content, as
/// tiles at sea do.
pub fn tile_text(id: TileId) -> String {
    let t = TileCoord::from(id);
    if t.x().is_multiple_of(5) {
        "sea".into()
    } else {
        format!("tile {}/{}/{}", t.z(), t.x(), t.y())
    }
}

/// How one read goes wrong.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    CutOff,
    Error(MapError),
}

#[derive(Debug)]
pub struct FakeMap {
    file: Bytes,
    /// Faults of the next reads, first one first.
    faults: Mutex<Vec<Option<Fault>>>,
    pub reads: AtomicUsize,
}

impl FakeMap {
    pub fn new() -> Self {
        static FILE: LazyLock<Bytes> = LazyLock::new(|| FakeMap::file(area::MAX_ZOOM));
        Self::with_file(FILE.clone())
    }

    /// A map whose header says that it ends at `max_zoom`.
    pub fn with_zoom(max_zoom: u8) -> Self {
        Self::with_file(Self::file(max_zoom))
    }

    fn with_file(file: Bytes) -> Self {
        Self {
            file,
            faults: Mutex::default(),
            reads: AtomicUsize::new(0),
        }
    }

    /// The area and enough around it that the file needs leaf directories, as
    /// the publisher's does.
    fn file(max_zoom: u8) -> Bytes {
        let around = MapBounds {
            west_deg: 148.5,
            south_deg: -35.8,
            east_deg: 149.8,
            north_deg: -34.8,
        };
        let mut file = Cursor::new(Vec::new());
        let mut writer = PmTilesWriter::new(TileType::Mvt)
            .max_zoom(max_zoom)
            .create(&mut file)
            .unwrap();
        for id in area::tile_ids(&around).unwrap() {
            writer
                .add_tile(TileCoord::from(id), tile_text(id).as_bytes())
                .unwrap();
        }
        writer.finalize().unwrap();
        file.into_inner().into()
    }

    /// The whole file, to put on a web server.
    pub fn bytes(&self) -> Bytes {
        self.file.clone()
    }

    pub fn with_faults(self, faults: Vec<Option<Fault>>) -> Self {
        *self.faults.lock().unwrap() = faults;
        self
    }

    /// Changes one byte in every packed tile; the directories stay sound.
    pub fn with_damaged_tiles(self) -> Self {
        let mut file = self.file.to_vec();
        let packed = |text: &str| {
            let mut gz = GzEncoder::new(Vec::new(), Level::default());
            gz.write_all(text.as_bytes()).unwrap();
            gz.finish().unwrap()
        };
        let magic = &packed("sea")[..4];
        let header = Header::try_from_bytes(self.file.slice(..127)).unwrap();
        let first_tile = header.data_offset() as usize;
        let end = first_tile + header.data_length() as usize;
        let starts: Vec<usize> = (first_tile..end - 16)
            .filter(|at| &file[*at..at + 4] == magic)
            .collect();
        // Only tiles; the header's end of the data keeps directories out.
        for at in &starts {
            file[at + 11] ^= 0x55;
        }
        Self {
            file: file.into(),
            ..self
        }
    }
}

impl Source for FakeMap {
    async fn read(&self, range: ByteRange) -> Result<Bytes, MapError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let fault = {
            let mut faults = self.faults.lock().unwrap();
            if faults.is_empty() { None } else { faults.remove(0) }
        };
        let start = range.start as usize;
        let end = (start + range.length as usize).min(self.file.len());
        let data = self.file.slice(start..end);
        match fault {
            None => Ok(data),
            Some(Fault::CutOff) => Ok(data.slice(..data.len() / 2)),
            Some(Fault::Error(error)) => Err(error),
        }
    }
}
