//! The maps on this computer: downloaded areas, and the world overview that
//! is part of the app.
//!
//! One area is one PMTiles file. Its name and date are in the file's own
//! metadata, so a file is always complete, or not there at all.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use flate2::read::GzDecoder;
use gcs_types::{MapArea, MapBounds};
use pmtiles::{
    CallerKey, Compression, HashMapCache, PmTilesReader, PmTilesStreamWriter, PmTilesWriter, TileCoord,
    TileType,
};
use serde::{Deserialize, Serialize};

use crate::MapError;
use crate::area::{self, MAX_ZOOM, OVERVIEW_MAX_ZOOM};
use crate::remote::TileData;

/// Zooms 0 to 5 of the whole world; made by `tools/maps/world_overview.py`.
static OVERVIEW: &[u8] = include_bytes!("../assets/world.pmtiles");
const EXTENSION: &str = "pmtiles";
/// Ending of a file that is still being written.
const PART_EXTENSION: &str = "part";
/// A part file this old belongs to no running download.
const PART_LEFT_OVER: Duration = Duration::from_secs(24 * 3600);
/// Kept free on the disk beside the new area.
const SPARE_BYTES: u64 = 200_000_000;
/// The directories of an area add about this share to its tiles.
const DIRECTORY_SHARE: u64 = 50;
/// Unpacked, a tile has a few MB at most. More is a broken file.
const MAX_TILE_BYTES: u64 = 64 * 1024 * 1024;

type AreaReader = PmTilesReader<File, HashMapCache>;

/// What the app writes into the metadata of an area's file.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Details {
    name: String,
    bounds: MapBounds,
    downloaded_unix_s: f64,
}

#[derive(Serialize, Deserialize)]
struct Metadata {
    dronesail: Details,
    #[serde(default)]
    attribution: String,
}

struct StoredArea {
    info: MapArea,
    path: PathBuf,
    reader: AreaReader,
}

/// Every map the app can show without the network.
pub struct Library {
    dir: PathBuf,
    /// Newest first: where two areas overlap, the newer one is shown.
    areas: RwLock<Vec<Arc<StoredArea>>>,
    overview: OnceLock<Option<PmTilesReader<Bytes, HashMapCache>>>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Library {
    /// Opens the areas in `dir`. A file that is no area is left alone.
    pub fn open(dir: PathBuf) -> Self {
        let mut areas = Vec::new();
        for path in files(&dir) {
            match path.extension().and_then(|e| e.to_str()) {
                Some(EXTENSION) => match open_area(&path) {
                    Ok(area) => areas.push(Arc::new(area)),
                    Err(error) => tracing::warn!(path = %path.display(), %error, "unreadable map area"),
                },
                Some(PART_EXTENSION) if is_left_over(&path) => {
                    if let Err(error) = fs::remove_file(&path) {
                        tracing::warn!(%error, "cannot remove an unfinished map area");
                    }
                }
                _ => {}
            }
        }
        sort(&mut areas);
        Self {
            dir,
            areas: RwLock::new(areas),
            overview: OnceLock::new(),
        }
    }

    /// The downloaded areas, newest first.
    pub fn areas(&self) -> Vec<MapArea> {
        self.read_areas().iter().map(|a| a.info.clone()).collect()
    }

    fn read_areas(&self) -> Vec<Arc<StoredArea>> {
        self.areas.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// A tile as plain vector tile data, or `None` where no map has it. The
    /// map then looks for a less detailed one, down to the overview.
    ///
    /// Blocks on the disk.
    pub fn tile(&self, zoom: u8, x: u32, y: u32) -> Option<Bytes> {
        let coord = TileCoord::new(zoom, x, y).ok()?;
        if zoom <= OVERVIEW_MAX_ZOOM {
            let tile = self.overview()?.get_tile(coord).map_err(MapError::bad_source);
            return unpacked("overview", tile);
        }
        self.read_areas()
            .iter()
            .filter(|a| area::has_tile(&a.info.bounds, zoom, x, y))
            .find_map(|a| unpacked(&a.info.id, a.reader.get_tile(coord).map_err(MapError::bad_source)))
    }

    fn overview(&self) -> Option<&PmTilesReader<Bytes, HashMapCache>> {
        self.overview
            .get_or_init(|| {
                PmTilesReader::try_from_source_and_cache(
                    Bytes::from_static(OVERVIEW),
                    HashMapCache::default(),
                )
                .inspect_err(|error| tracing::error!(%error, "the built-in map is broken"))
                .ok()
            })
            .as_ref()
    }

    /// Free space for new areas; `None` when the system does not tell.
    pub fn free_bytes(&self) -> Option<u64> {
        // The folder itself comes with the first area.
        let existing = self.dir.ancestors().find(|d| d.is_dir())?;
        fs4::available_space(existing)
            .inspect_err(|error| tracing::warn!(%error, "cannot read the free disk space"))
            .ok()
    }

    /// Whether an area with this much tile data fits on the disk.
    pub fn check_space(&self, tiles_bytes: u64) -> Result<(), MapError> {
        let needed_bytes = tiles_bytes + tiles_bytes / DIRECTORY_SHARE + SPARE_BYTES;
        match self.free_bytes() {
            Some(free_bytes) if free_bytes < needed_bytes => Err(MapError::NotEnoughSpace {
                needed_bytes,
                free_bytes,
            }),
            _ => Ok(()),
        }
    }

    /// Starts the file of a new area. It joins the library with
    /// [`Library::add`]; dropped before that, it is deleted.
    pub fn new_area(&self, name: &str, bounds: MapBounds) -> Result<NewArea, MapError> {
        fs::create_dir_all(&self.dir).map_err(MapError::file)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let path = self.dir.join(format!("area-{}.{EXTENSION}", now.as_millis()));
        NewArea::create(
            path,
            Details {
                name: name.to_owned(),
                bounds,
                downloaded_unix_s: now.as_secs_f64(),
            },
        )
    }

    /// Finishes a new area and shows it from now on.
    pub fn add(&self, new: NewArea) -> Result<MapArea, MapError> {
        let area = open_area(&new.finish()?)?;
        let info = area.info.clone();
        let mut areas = self.areas.write().unwrap_or_else(PoisonError::into_inner);
        areas.push(Arc::new(area));
        sort(&mut areas);
        Ok(info)
    }

    /// Deletes an area from the disk.
    pub fn delete(&self, id: &str) -> Result<(), MapError> {
        let mut areas = self.areas.write().unwrap_or_else(PoisonError::into_inner);
        let at = areas
            .iter()
            .position(|a| a.info.id == id)
            .ok_or(MapError::NotFound)?;
        match fs::remove_file(&areas[at].path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(MapError::file(error)),
            _ => {
                areas.remove(at);
                Ok(())
            }
        }
    }
}

/// The file of an area while its tiles arrive.
pub struct NewArea {
    path: PathBuf,
    part: PartFile,
    writer: PmTilesStreamWriter<File, CallerKey<u64>>,
}

impl std::fmt::Debug for NewArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewArea")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Removes the file, unless it was renamed.
struct PartFile(PathBuf);

impl Drop for PartFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "cannot remove an unfinished map area");
        }
    }
}

impl NewArea {
    fn create(path: PathBuf, details: Details) -> Result<Self, MapError> {
        let part = PartFile(path.with_extension(PART_EXTENSION));
        // `create_new`: never into a file that another download writes.
        let file = File::create_new(&part.0).map_err(MapError::file)?;
        let bounds = details.bounds;
        let metadata = serde_json::to_string(&Metadata {
            dronesail: details,
            attribution: "© OpenStreetMap contributors, Protomaps, ESA WorldCover".into(),
        })
        .map_err(MapError::file)?;
        let writer = PmTilesWriter::new(TileType::Mvt)
            .precompressed(Compression::Gzip)
            .min_zoom(OVERVIEW_MAX_ZOOM + 1)
            .max_zoom(MAX_ZOOM)
            .bounds(
                bounds.west_deg,
                bounds.south_deg,
                bounds.east_deg,
                bounds.north_deg,
            )
            .metadata(metadata)
            .dedup_by_key::<u64>()
            .create(file)
            .map_err(MapError::file)?;
        Ok(Self { path, part, writer })
    }

    /// Writes downloaded tiles. Each must unpack: gzip carries a checksum, so
    /// this finds data that was damaged on the way.
    pub fn write(&mut self, tiles: &[TileData]) -> Result<(), MapError> {
        for TileData { tile, data } in tiles {
            unpack(data).map_err(|error| MapError::Network(format!("a tile is damaged: {error}")))?;
            for id in &tile.ids {
                self.writer
                    .add_tile(TileCoord::from(*id), data, Some(tile.start))
                    .map_err(MapError::file)?;
            }
        }
        Ok(())
    }

    /// Completes the file. Only then does it get its name.
    fn finish(self) -> Result<PathBuf, MapError> {
        self.writer.finalize().map_err(MapError::file)?;
        File::options()
            .write(true)
            .open(&self.part.0)
            .and_then(|file| file.sync_all())
            .and_then(|()| fs::rename(&self.part.0, &self.path))
            .map_err(MapError::file)?;
        Ok(self.path)
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%error, "cannot read the map folder");
            }
            Vec::new()
        }
    }
}

fn is_left_over(part: &Path) -> bool {
    fs::metadata(part)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > PART_LEFT_OVER))
}

fn open_area(path: &Path) -> Result<StoredArea, MapError> {
    let id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| MapError::file("unreadable file name"))?
        .to_owned();
    let bytes = fs::metadata(path).map_err(MapError::file)?.len();
    let file = File::open(path).map_err(MapError::file)?;
    let reader = PmTilesReader::try_from_source_and_cache(file, HashMapCache::default())
        .map_err(MapError::bad_source)?;
    let header = reader.get_header();
    // A copy that was cut off still has its header.
    let end = header.leaf_offset().saturating_add(header.leaf_length());
    let end = end.max(header.data_offset().saturating_add(header.data_length()));
    if end > bytes {
        return Err(MapError::bad_source("the file is cut off"));
    }
    if header.tile_type != TileType::Mvt || header.tile_compression != Compression::Gzip {
        return Err(MapError::bad_source("not a vector map"));
    }
    let metadata = reader.get_metadata().map_err(MapError::bad_source)?;
    let Metadata { dronesail, .. } = serde_json::from_str(&metadata).map_err(MapError::bad_source)?;
    if !area::is_valid(&dronesail.bounds) {
        return Err(MapError::BadArea);
    }
    Ok(StoredArea {
        info: MapArea {
            id,
            name: dronesail.name,
            bounds: dronesail.bounds,
            bytes: bytes as f64,
            downloaded_unix_s: dronesail.downloaded_unix_s,
        },
        path: path.to_owned(),
        reader,
    })
}

fn sort(areas: &mut [Arc<StoredArea>]) {
    areas.sort_by(|a, b| {
        b.info
            .downloaded_unix_s
            .total_cmp(&a.info.downloaded_unix_s)
            .then_with(|| b.info.id.cmp(&a.info.id))
    });
}

fn unpack(packed: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    GzDecoder::new(packed)
        .take(MAX_TILE_BYTES)
        .read_to_end(&mut data)?;
    Ok(data)
}

/// A broken tile is a missing one: the map draws a less detailed one there.
fn unpacked(map: &str, tile: Result<Option<Bytes>, MapError>) -> Option<Bytes> {
    tile.and_then(|t| t.map(|t| unpack(&t).map_err(MapError::bad_source)).transpose())
        .inspect_err(|error| tracing::warn!(map, %error, "unreadable map tile"))
        .ok()?
        .map(Bytes::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{AREA, FakeMap, tile_text};
    use crate::remote::Remote;

    async fn download(library: &Library, name: &str, map: FakeMap) -> Result<MapArea, MapError> {
        let remote = Remote::open(map).await?;
        let plan = remote.plan(&AREA).await?;
        let mut new = library.new_area(name, AREA)?;
        remote
            .download(&plan, |tiles, _| std::future::ready(new.write(&tiles)))
            .await?;
        library.add(new)
    }

    #[tokio::test]
    async fn an_area_is_served_after_the_download_and_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("maps"));
        assert!(library.areas().is_empty());
        let area = download(&library, "Canberra", FakeMap::new()).await.unwrap();
        assert_eq!((area.name.as_str(), area.bounds), ("Canberra", AREA));

        for library in [library, Library::open(dir.path().join("maps"))] {
            assert_eq!(library.areas(), vec![area.clone()]);
            for id in area::tile_ids(&AREA).unwrap() {
                let t = TileCoord::from(id);
                let tile = library.tile(t.z(), t.x(), t.y()).unwrap();
                assert_eq!(tile, tile_text(id).as_bytes());
            }
            assert_eq!(library.tile(15, 0, 0), None, "outside the area");
        }
        let names: Vec<_> = files(&dir.path().join("maps"));
        assert_eq!(names.len(), 1, "no part file stays: {names:?}");
    }

    #[test]
    fn the_overview_has_the_whole_world() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().to_owned());
        for zoom in 0..=OVERVIEW_MAX_ZOOM {
            let side = 1 << zoom;
            for x in 0..side {
                for y in 0..side {
                    assert!(library.tile(zoom, x, y).is_some(), "{zoom}/{x}/{y}");
                }
            }
        }
        assert_eq!(library.tile(OVERVIEW_MAX_ZOOM + 1, 0, 0), None);
        assert_eq!(library.tile(3, 8, 0), None, "not a tile");
    }

    #[tokio::test(start_paused = true)]
    async fn a_damaged_tile_ends_the_download_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().to_owned());
        let result = download(&library, "Canberra", FakeMap::new().with_damaged_tiles()).await;
        assert!(matches!(result, Err(MapError::Network(_))), "{result:?}");
        assert!(library.areas().is_empty());
        assert!(files(dir.path()).is_empty());
    }

    #[tokio::test]
    async fn a_cut_off_file_is_no_area() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().to_owned());
        download(&library, "Canberra", FakeMap::new()).await.unwrap();
        drop(library);
        let path = files(dir.path()).remove(0);
        let whole = fs::read(&path).unwrap();
        for length in [0, 50, 127, 20_000, whole.len() - 1] {
            fs::write(&path, &whole[..length]).unwrap();
            assert!(
                Library::open(dir.path().to_owned()).areas().is_empty(),
                "{length}"
            );
        }
        assert!(path.exists(), "the app deletes only what the user deletes");
    }

    #[tokio::test]
    async fn deletes_only_its_own_areas() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("maps"));
        let outside = dir.path().join("other.pmtiles");
        fs::write(&outside, b"mine").unwrap();
        let area = download(&library, "Canberra", FakeMap::new()).await.unwrap();
        assert_eq!(library.delete("../other"), Err(MapError::NotFound));
        assert!(outside.exists());
        library.delete(&area.id).unwrap();
        assert!(library.areas().is_empty());
        assert!(files(&dir.path().join("maps")).is_empty());
        assert_eq!(library.delete(&area.id), Err(MapError::NotFound));
    }

    #[test]
    fn knows_whether_the_disk_has_room() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("not/there/yet"));
        assert!(library.free_bytes().is_some_and(|free| free > 0));
        assert!(matches!(
            library.check_space(u64::MAX / 4),
            Err(MapError::NotEnoughSpace { .. })
        ));
    }

    #[test]
    fn removes_only_old_part_files() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a.part"), dir.path().join("b.part"));
        fs::write(&old, b"x").unwrap();
        fs::write(&new, b"x").unwrap();
        let long_ago = SystemTime::now() - 2 * PART_LEFT_OVER;
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        Library::open(dir.path().to_owned());
        assert_eq!((old.exists(), new.exists()), (false, true));
    }
}
