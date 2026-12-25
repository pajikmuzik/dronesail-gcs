//! Cutting an area out of the publisher's map, which stays on its server.
//!
//! PMTiles (github.com/protomaps/PMTiles, spec v3): a header of 127 bytes and
//! the root directory lie in the first 16 KiB. The root points to leaf
//! directories, a leaf to tiles. Tiles that are near each other on the map are
//! near each other in the file, so an area is some hundred ranges, not one per
//! tile.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use flate2::read::GzDecoder;
use gcs_types::MapBounds;
use pmtiles::{Compression, Directory, Header, TileId, TileType};
use tokio::task::JoinHandle;

use crate::MapError;
use crate::area::{self, MAX_AREA_BYTES, MAX_ZOOM};

/// Header and root directory are within these first bytes (PMTiles spec).
const HEAD_BYTES: u64 = 16 * 1024;
const HEADER_BYTES: usize = 127;
/// The spec allows leaves below leaves; the crate gives up here as well.
const MAX_DEPTH: u8 = 3;
/// A leaf directory of the publisher's file has about 120 kB, unpacked twice
/// that. Much more is not a directory.
const MAX_LEAF_BYTES: u64 = 4 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 64 * 1024 * 1024;
/// Leaves kept for the next estimate, while the user moves the frame.
const MAX_KEPT_LEAVES: usize = 200;
/// Reading over a small gap costs less than another request.
const MAX_GAP_BYTES: u64 = 32 * 1024;
/// One request asks for at most this much (one tile may be larger).
const MAX_READ_BYTES: u64 = 2 * 1024 * 1024;
/// Requests on the way at the same time.
const PARALLEL_READS: usize = 4;
/// Waiting times before a failed read is tried again.
const RETRY_AFTER: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];

/// A part of the publisher's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteRange {
    pub start: u64,
    pub length: u64,
}

/// Reads parts of the publisher's file. Every read must be of the same version
/// of it; a source that sees another one reports [`MapError::SourceChanged`].
pub trait Source: Send + Sync + 'static {
    fn read(&self, range: ByteRange) -> impl Future<Output = Result<Bytes, MapError>> + Send;
}

/// Tiles with the same content, and where that is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTile {
    /// Start in the publisher's file. Unique in a plan.
    pub start: u64,
    pub length: u32,
    pub ids: Vec<TileId>,
}

/// Tiles that one request brings.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Batch {
    range: ByteRange,
    tiles: Vec<StoredTile>,
}

/// What to download for an area.
#[derive(Debug, Clone)]
pub struct Plan {
    pub bounds: MapBounds,
    pub tiles_bytes: u64,
    batches: Vec<Batch>,
}

/// A downloaded tile, still compressed.
#[derive(Debug, Clone)]
pub struct TileData {
    pub tile: StoredTile,
    pub data: Bytes,
}

/// The publisher's file, opened.
pub struct Remote<S> {
    source: Arc<S>,
    header: Header,
    root: Arc<Directory>,
    leaves: Mutex<HashMap<ByteRange, Arc<Directory>>>,
}

impl<S> std::fmt::Debug for Remote<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote").finish_non_exhaustive()
    }
}

impl<S: Source> Remote<S> {
    /// Reads the header and the root directory.
    pub async fn open(source: S) -> Result<Self, MapError> {
        let source = Arc::new(source);
        let head = read(
            &source,
            ByteRange {
                start: 0,
                length: HEAD_BYTES,
            },
        )
        .await?;
        let header = Header::try_from_bytes(head.slice(..HEADER_BYTES)).map_err(MapError::bad_source)?;
        if header.tile_type != TileType::Mvt
            || header.tile_compression != Compression::Gzip
            || header.internal_compression() != Compression::Gzip
            || header.max_zoom < MAX_ZOOM
        {
            return Err(MapError::bad_source(format!(
                "vector tiles to zoom {MAX_ZOOM} with gzip expected"
            )));
        }
        let root = (header.root_offset() as usize)
            .checked_add(header.root_length() as usize)
            .filter(|end| *end <= head.len())
            .and_then(|end| head.get(header.root_offset() as usize..end))
            .ok_or_else(|| MapError::bad_source("no root directory"))?;
        let root = Arc::new(directory(root)?);
        Ok(Self {
            source,
            header,
            root,
            leaves: Mutex::default(),
        })
    }

    /// Finds the area's tiles. Their size is then known exactly.
    pub async fn plan(&self, bounds: &MapBounds) -> Result<Plan, MapError> {
        let mut tiles: BTreeMap<u64, StoredTile> = BTreeMap::new();
        let mut level = vec![(self.root.clone(), area::tile_ids(bounds)?)];
        for _ in 0..=MAX_DEPTH {
            let mut leaves: BTreeMap<u64, (ByteRange, Vec<TileId>)> = BTreeMap::new();
            for (directory, ids) in level {
                for id in ids {
                    // A tile the publisher has not is empty there as well.
                    let Some(entry) = directory.find_tile_id(id) else {
                        continue;
                    };
                    let length = u64::from(entry.length());
                    if entry.is_leaf() {
                        let start = position(self.header.leaf_offset(), entry.offset())?;
                        leaves
                            .entry(start)
                            .or_insert_with(|| (ByteRange { start, length }, Vec::new()))
                            .1
                            .push(id);
                    } else {
                        let start = position(self.header.data_offset(), entry.offset())?;
                        let length = entry.length();
                        let tile = tiles.entry(start).or_insert_with(|| StoredTile {
                            start,
                            length,
                            ids: Vec::new(),
                        });
                        if tile.length != length {
                            return Err(MapError::bad_source("two tiles overlap"));
                        }
                        tile.ids.push(id);
                    }
                }
            }
            if leaves.is_empty() {
                if tiles.is_empty() {
                    return Err(MapError::Empty);
                }
                return Ok(Plan::new(*bounds, tiles.into_values()));
            }
            level = self.read_leaves(leaves.into_values().collect()).await?;
        }
        Err(MapError::bad_source("directories too deep"))
    }

    async fn read_leaves(
        &self,
        wanted: Vec<(ByteRange, Vec<TileId>)>,
    ) -> Result<Vec<(Arc<Directory>, Vec<TileId>)>, MapError> {
        let kept = |range: &ByteRange| {
            let leaves = self.leaves.lock().unwrap_or_else(PoisonError::into_inner);
            leaves.get(range).cloned()
        };
        let missing: Vec<ByteRange> = wanted
            .iter()
            .map(|(range, _)| *range)
            .filter(|range| kept(range).is_none())
            .collect();
        if missing.iter().any(|r| r.length > MAX_LEAF_BYTES) {
            return Err(MapError::bad_source("a directory is too large"));
        }
        let mut read = HashMap::new();
        let mut reads = Reads::new(self.source.clone(), missing);
        while let Some((range, data)) = reads.next().await? {
            read.insert(range, Arc::new(directory(&data)?));
        }
        let mut found = Vec::with_capacity(wanted.len());
        for (range, ids) in wanted {
            let leaf = read.get(&range).cloned().or_else(|| kept(&range));
            // Only if another plan emptied the cache just now.
            let Some(leaf) = leaf else {
                return Err(MapError::Network("read again".into()));
            };
            found.push((leaf, ids));
        }
        let mut leaves = self.leaves.lock().unwrap_or_else(PoisonError::into_inner);
        if leaves.len() + read.len() > MAX_KEPT_LEAVES {
            leaves.clear();
        }
        leaves.extend(read);
        Ok(found)
    }

    /// Downloads the plan's tiles and hands them to `take` in turn. `take`
    /// gets the tiles of one request and how much was downloaded so far.
    pub async fn download<F, Fut>(&self, plan: &Plan, mut take: F) -> Result<(), MapError>
    where
        F: FnMut(Vec<TileData>, u64) -> Fut,
        Fut: Future<Output = Result<(), MapError>>,
    {
        let mut done_bytes = 0;
        let mut reads = Reads::new(
            self.source.clone(),
            plan.batches.iter().map(|b| b.range).collect(),
        );
        for batch in &plan.batches {
            let Some((range, data)) = reads.next().await? else {
                return Err(MapError::Network("a part is missing".into()));
            };
            let tiles = batch
                .tiles
                .iter()
                .map(|tile| {
                    let from = (tile.start - range.start) as usize;
                    TileData {
                        tile: tile.clone(),
                        data: data.slice(from..from + tile.length as usize),
                    }
                })
                .collect();
            done_bytes += batch.tiles.iter().map(|t| u64::from(t.length)).sum::<u64>();
            take(tiles, done_bytes).await?;
        }
        Ok(())
    }
}

impl Plan {
    /// `tiles` come in the order of their place in the file.
    fn new(bounds: MapBounds, tiles: impl Iterator<Item = StoredTile>) -> Self {
        let mut batches: Vec<Batch> = Vec::new();
        let mut tiles_bytes = 0;
        for tile in tiles {
            tiles_bytes += u64::from(tile.length);
            let end = tile.start + u64::from(tile.length);
            if let Some(batch) = batches.last_mut() {
                let batch_end = batch.range.start + batch.range.length;
                let grown = end.max(batch_end) - batch.range.start;
                if tile.start <= batch_end + MAX_GAP_BYTES && grown <= MAX_READ_BYTES {
                    batch.range.length = grown;
                    batch.tiles.push(tile);
                    continue;
                }
            }
            batches.push(Batch {
                range: ByteRange {
                    start: tile.start,
                    length: u64::from(tile.length),
                },
                tiles: vec![tile],
            });
        }
        Self {
            bounds,
            tiles_bytes,
            batches,
        }
    }

    /// Whether one area may be this large.
    pub fn fits_limit(&self) -> bool {
        self.tiles_bytes <= MAX_AREA_BYTES
    }

    pub fn requests(&self) -> usize {
        self.batches.len()
    }
}

/// Several reads at once, given back in order. Dropping it stops them.
struct Reads<S> {
    source: Arc<S>,
    waiting: VecDeque<ByteRange>,
    running: VecDeque<(ByteRange, JoinHandle<Result<Bytes, MapError>>)>,
}

impl<S: Source> Reads<S> {
    fn new(source: Arc<S>, ranges: Vec<ByteRange>) -> Self {
        Self {
            source,
            waiting: ranges.into(),
            running: VecDeque::new(),
        }
    }

    async fn next(&mut self) -> Result<Option<(ByteRange, Bytes)>, MapError> {
        while self.running.len() < PARALLEL_READS
            && let Some(range) = self.waiting.pop_front()
        {
            let source = self.source.clone();
            let task = tokio::spawn(async move { read(&source, range).await });
            self.running.push_back((range, task));
        }
        // Stays in the queue while it runs, so a dropped `next` stops it too.
        let Some((range, task)) = self.running.front_mut() else {
            return Ok(None);
        };
        let range = *range;
        let data = task.await.map_err(|e| MapError::Network(e.to_string()));
        self.running.pop_front();
        Ok(Some((range, data??)))
    }
}

impl<S> Drop for Reads<S> {
    fn drop(&mut self) {
        for (_, task) in &self.running {
            task.abort();
        }
    }
}

/// Reads exactly one range, and tries again when the network fails or the
/// answer was cut off.
async fn read<S: Source>(source: &Arc<S>, range: ByteRange) -> Result<Bytes, MapError> {
    let mut waits = RETRY_AFTER.iter();
    loop {
        let result = match source.read(range).await {
            Ok(data) if data.len() as u64 == range.length => return Ok(data),
            Ok(data) => Err(MapError::Network(format!(
                "got {} of {} bytes",
                data.len(),
                range.length
            ))),
            Err(error) => Err(error),
        };
        match (&result, waits.next()) {
            (Err(MapError::Network(message)), Some(wait)) => {
                tracing::debug!(message, "map read failed, trying again");
                tokio::time::sleep(*wait).await;
            }
            _ => return result,
        }
    }
}

fn position(section: u64, offset: u64) -> Result<u64, MapError> {
    section
        .checked_add(offset)
        .ok_or_else(|| MapError::bad_source("a tile lies outside the file"))
}

fn directory(packed: &[u8]) -> Result<Directory, MapError> {
    let mut data = Vec::new();
    GzDecoder::new(packed)
        .take(MAX_UNPACKED_BYTES)
        .read_to_end(&mut data)
        .map_err(MapError::bad_source)?;
    Directory::try_from(Bytes::from(data)).map_err(MapError::bad_source)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::fake::{AREA, FakeMap, Fault};

    fn network() -> Option<Fault> {
        Some(Fault::Error(MapError::Network("reset".into())))
    }

    async fn collect(remote: &Remote<FakeMap>, plan: &Plan) -> Result<Vec<TileData>, MapError> {
        let mut all = Vec::new();
        let mut last = 0;
        remote
            .download(plan, |tiles, done| {
                assert!(done > last, "progress only grows");
                last = done;
                all.extend(tiles);
                std::future::ready(Ok(()))
            })
            .await?;
        assert_eq!(last, plan.tiles_bytes);
        Ok(all)
    }

    #[tokio::test]
    async fn the_estimate_is_the_exact_size_of_the_tiles() {
        let remote = Remote::open(FakeMap::new()).await.unwrap();
        let plan = remote.plan(&AREA).await.unwrap();
        let tiles = collect(&remote, &plan).await.unwrap();
        assert_eq!(
            plan.tiles_bytes,
            tiles.iter().map(|t| t.data.len() as u64).sum::<u64>()
        );
        // Each tile once, although some share their content.
        let mut ids: Vec<u64> = tiles
            .iter()
            .flat_map(|t| &t.tile.ids)
            .map(|i| i.value())
            .collect();
        ids.sort_unstable();
        let wanted: Vec<u64> = area::tile_ids(&AREA).unwrap().iter().map(|i| i.value()).collect();
        assert_eq!(ids, wanted);
        assert!(tiles.len() < wanted.len());
    }

    #[tokio::test]
    async fn a_second_estimate_reads_no_directory_again() {
        let remote = Remote::open(FakeMap::new()).await.unwrap();
        remote.plan(&AREA).await.unwrap();
        let reads = remote.source.reads.load(Ordering::Relaxed);
        assert!(reads > 1, "the fake map has leaf directories");
        remote.plan(&AREA).await.unwrap();
        assert_eq!(remote.source.reads.load(Ordering::Relaxed), reads);
    }

    #[tokio::test]
    async fn an_area_outside_the_map_is_refused() {
        let mut remote = Remote::open(FakeMap::new()).await.unwrap();
        remote.root = Arc::default();
        assert!(matches!(remote.plan(&AREA).await, Err(MapError::Empty)));
    }

    #[test]
    fn near_tiles_share_a_request_and_far_ones_do_not() {
        let tile = |start, length| StoredTile {
            start,
            length,
            ids: vec![],
        };
        let half = (MAX_READ_BYTES / 2) as u32;
        let next = 100 + 50 + MAX_GAP_BYTES;
        let plan = Plan::new(
            AREA,
            [
                tile(100, 50),
                tile(next, 10),
                tile(next + 10 + MAX_GAP_BYTES + 1, half),
                tile(next + 11 + MAX_GAP_BYTES + u64::from(half), half + 1),
            ]
            .into_iter(),
        );
        let lengths: Vec<u64> = plan.batches.iter().map(|b| b.range.length).collect();
        assert_eq!(
            lengths,
            [60 + MAX_GAP_BYTES, u64::from(half), u64::from(half) + 1]
        );
        assert_eq!(plan.tiles_bytes, 61 + 2 * u64::from(half));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_or_cut_off_read_is_tried_again() {
        let faults = vec![network(), Some(Fault::CutOff)];
        let remote = Remote::open(FakeMap::new().with_faults(faults)).await.unwrap();
        assert_eq!(remote.source.reads.load(Ordering::Relaxed), 3);
        remote.plan(&AREA).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_after_three_tries() {
        let faults = vec![network(), network(), Some(Fault::CutOff)];
        let error = Remote::open(FakeMap::new().with_faults(faults))
            .await
            .unwrap_err();
        assert!(matches!(error, MapError::Network(m) if m.starts_with("got 8192 of 16384")));
    }

    #[tokio::test]
    async fn a_replaced_map_is_not_tried_again() {
        let remote = Remote::open(FakeMap::new()).await.unwrap();
        let plan = remote.plan(&AREA).await.unwrap();
        let before = remote.source.reads.load(Ordering::Relaxed);
        let remote = Remote {
            source: Arc::new(FakeMap::new().with_faults(vec![Some(Fault::Error(MapError::SourceChanged))])),
            ..remote
        };
        assert_eq!(
            collect(&remote, &plan).await.unwrap_err(),
            MapError::SourceChanged
        );
        assert!(before > 0 && remote.source.reads.load(Ordering::Relaxed) <= PARALLEL_READS);
    }

    #[tokio::test]
    async fn refuses_a_file_that_is_no_detailed_vector_map() {
        let error = Remote::open(FakeMap::with_zoom(12)).await.unwrap_err();
        assert!(matches!(error, MapError::BadSource(_)));
    }

    #[tokio::test]
    async fn a_directory_that_leads_nowhere_is_a_bad_source() {
        assert!(matches!(directory(b"<html>"), Err(MapError::BadSource(_))));
        assert!(matches!(position(u64::MAX, 1), Err(MapError::BadSource(_))));
    }
}
