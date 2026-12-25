//! Map tile proxy behind the `tile://` protocol, with a size-capped disk cache.
//!
//! The map asks for `tile://localhost/{source}/{z}/{x}/{y}` (on Windows,
//! `http://tile.localhost/…`). A cached tile is served from disk; otherwise it
//! is fetched from the source, stored, and served. Offline, cached tiles keep
//! working and missing ones fail quietly.
//!
//! Sources follow ADR 0003: the OpenStreetMap standard tiles (worldwide; used
//! under the OSM tile usage policy), EOX Sentinel-2 cloudless 2016 (CC BY 4.0),
//! and the user's own source, which is cached only if the user allows it. The
//! source `offline` is the vector map on this computer (ADR 0019).
//!
//! OSM tile usage policy (operations.osmfoundation.org/policies/tiles): a
//! distinct User-Agent, tiles cached for at least 7 days, only tiles the user
//! is viewing (no bulk download or offline prefetch), visible attribution. A
//! cached OSM tile is re-fetched once it is older than [`OSM_REFRESH`]; if that
//! fails (offline), the cached copy is still served.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use gcs_maps::library::Library;
use gcs_types::{CustomTileSource, Settings};
use serde::Serialize;
use specta::Type;
use tauri::http::{Response, StatusCode, header};

use crate::whole_file;

/// A built-in tile source. `{z}/{x}/{y}` in the template are replaced.
struct BuiltIn {
    id: &'static str,
    template: &'static str,
    /// A cached tile older than this is fetched again (`None`: never; the
    /// imagery does not change).
    refresh_after: Option<Duration>,
}

/// OSM asks for at least 7 days of caching; tiles are refreshed after that.
const OSM_REFRESH: Duration = Duration::from_secs(7 * 24 * 3600);

const BUILT_IN: [BuiltIn; 2] = [
    BuiltIn {
        id: "osm",
        template: "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
        refresh_after: Some(OSM_REFRESH),
    },
    BuiltIn {
        id: "s2-2016",
        template: "https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless_3857/default/g/{z}/{y}/{x}.jpg",
        refresh_after: None,
    },
];
/// Cache folders of sources that were removed; deleted at start-up.
const RETIRED_SOURCES: [&str; 1] = ["cuzk-ortho"];
/// Id of the user's keyed source in tile URLs.
pub const CUSTOM_SOURCE: &str = "custom";
/// Id of the offline vector map in tile URLs.
const OFFLINE_SOURCE: &str = "offline";
/// Highest zoom any source is asked for.
const MAX_ZOOM: u32 = 22;
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
/// The cache is checked against its cap after this many new tiles.
const PRUNE_EVERY: u32 = 200;
/// Pruning frees space down to this share of the cap.
const PRUNE_TARGET: f64 = 0.9;
const BYTES_PER_MB: u64 = 1024 * 1024;

/// What the cache holds, for the Preferences page.
#[derive(Debug, Clone, Copy, Serialize, Type)]
pub struct TileCacheInfo {
    pub bytes: f64,
    pub files: u32,
}

#[derive(Debug, Clone)]
struct Config {
    custom: Option<CustomTileSource>,
    cap_bytes: u64,
}

/// The tile proxy, shared by all protocol requests.
#[derive(Debug, Clone)]
pub struct Tiles {
    client: reqwest::Client,
    dir: PathBuf,
    offline: Arc<Library>,
    config: Arc<Mutex<Config>>,
    new_tiles: Arc<AtomicU32>,
}

/// A resolved tile source.
struct Source {
    template: String,
    /// `None`: do not cache.
    cache_dir: Option<PathBuf>,
    refresh_after: Option<Duration>,
}

/// One parsed tile request.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TileRequest {
    source: String,
    z: u32,
    x: u32,
    y: u32,
}

impl Tiles {
    pub fn new(dir: PathBuf, offline: Arc<Library>, settings: &Settings) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(crate::identity::USER_AGENT_WITH_CONTACT)
            .timeout(FETCH_TIMEOUT)
            .build()
            .unwrap_or_else(|err| {
                tracing::error!(%err, "tile HTTP client setup failed; using defaults");
                reqwest::Client::new()
            });
        let tiles = Self {
            client,
            dir,
            offline,
            config: Arc::new(Mutex::new(Config {
                custom: None,
                cap_bytes: 0,
            })),
            new_tiles: Arc::new(AtomicU32::new(0)),
        };
        tiles.apply(settings);
        tiles.remove_retired();
        tiles
    }

    /// Frees the space of sources the app no longer offers.
    fn remove_retired(&self) {
        let dirs: Vec<PathBuf> = RETIRED_SOURCES.iter().map(|id| self.dir.join(id)).collect();
        tauri::async_runtime::spawn_blocking(move || {
            for dir in dirs.iter().filter(|d| d.exists()) {
                match std::fs::remove_dir_all(dir) {
                    Ok(()) => tracing::info!(dir = %dir.display(), "removed a retired tile cache"),
                    Err(err) => tracing::warn!(%err, "cannot remove a retired tile cache"),
                }
            }
        });
    }

    /// Takes the custom source and cache size from new settings.
    pub fn apply(&self, settings: &Settings) {
        let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
        config.custom = settings.map_custom_source.clone();
        config.cap_bytes = u64::from(settings.tile_cache_mb) * BYTES_PER_MB;
    }

    fn config(&self) -> Config {
        self.config.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Answers one `tile://` request.
    pub async fn serve(&self, path: &str) -> Response<Vec<u8>> {
        let Some(request) = parse_path(path) else {
            return empty(StatusCode::BAD_REQUEST);
        };
        if request.source == OFFLINE_SOURCE {
            return self.serve_offline(&request).await;
        }
        let config = self.config();
        let Some(source) = self.source(&request.source, &config) else {
            return empty(StatusCode::NOT_FOUND);
        };
        let file = source.cache_dir.map(|dir| {
            dir.join(request.z.to_string())
                .join(request.x.to_string())
                .join(request.y.to_string())
        });
        let cached = match &file {
            Some(file) => read_cached(file).await,
            None => None,
        };
        if let Some((bytes, age)) = &cached
            && source.refresh_after.is_none_or(|limit| *age < limit)
        {
            return image(bytes.clone());
        }
        let url = source
            .template
            .replace("{z}", &request.z.to_string())
            .replace("{x}", &request.x.to_string())
            .replace("{y}", &request.y.to_string());
        match self.fetch(&url).await {
            Ok(bytes) => {
                if let Some(file) = file {
                    self.store(file, bytes.clone(), config.cap_bytes);
                }
                image(bytes)
            }
            // Offline or refused: an old tile is better than none.
            Err(status) => match cached {
                Some((bytes, _)) => image(bytes),
                None => empty(status),
            },
        }
    }

    /// A tile of the offline map. 404 tells the map to draw a less detailed
    /// tile instead (`sparse` in `basemap.ts`); any other answer would not.
    async fn serve_offline(&self, request: &TileRequest) -> Response<Vec<u8>> {
        let library = self.offline.clone();
        let (z, x, y) = (request.z as u8, request.x, request.y);
        let tile = tokio::task::spawn_blocking(move || library.tile(z, x, y)).await;
        match tile {
            Ok(Some(tile)) => vector(tile.into()),
            Ok(None) => empty(StatusCode::NOT_FOUND),
            Err(error) => {
                tracing::error!(%error, "offline map tile failed");
                empty(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }

    /// Where a source's tiles come from and how they are cached.
    fn source(&self, id: &str, config: &Config) -> Option<Source> {
        if let Some(built_in) = BUILT_IN.iter().find(|s| s.id == id) {
            return Some(Source {
                template: built_in.template.to_owned(),
                cache_dir: Some(self.dir.join(id)),
                refresh_after: built_in.refresh_after,
            });
        }
        if id == CUSTOM_SOURCE {
            let custom = config.custom.as_ref()?;
            if !is_valid_template(&custom.url_template) {
                return None;
            }
            // One folder per URL, so a new provider never shows old tiles.
            let dir = custom.cache.then(|| {
                self.dir
                    .join(format!("custom-{:016x}", fnv1a(custom.url_template.as_bytes())))
            });
            return Some(Source {
                template: custom.url_template.clone(),
                cache_dir: dir,
                refresh_after: None,
            });
        }
        None
    }

    async fn fetch(&self, url: &str) -> Result<Vec<u8>, StatusCode> {
        let response = self.client.get(url).send().await.map_err(|err| {
            tracing::debug!(target: "tiles", %err, "tile fetch failed");
            StatusCode::BAD_GATEWAY
        })?;
        let status = response.status();
        if !status.is_success() {
            tracing::debug!(target: "tiles", %status, "tile source refused");
            return Err(if status == reqwest::StatusCode::NOT_FOUND {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_GATEWAY
            });
        }
        let bytes = response.bytes().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
        if image_type(&bytes).is_none() {
            // An HTML error page or similar: never cache it as a tile.
            return Err(StatusCode::BAD_GATEWAY);
        }
        Ok(bytes.to_vec())
    }

    /// Writes a tile in the background and prunes the cache now and then.
    fn store(&self, file: PathBuf, bytes: Vec<u8>, cap_bytes: u64) {
        let prune = self.new_tiles.fetch_add(1, Ordering::Relaxed) % PRUNE_EVERY == PRUNE_EVERY - 1;
        let dir = self.dir.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(err) = whole_file::write(&file, &bytes) {
                tracing::warn!(%err, "cannot cache tile");
            }
            if prune {
                prune_cache(&dir, cap_bytes);
            }
        });
    }

    pub fn info(&self) -> TileCacheInfo {
        let files = cache_files(&self.dir);
        TileCacheInfo {
            bytes: files.iter().map(|f| f.1).sum::<u64>() as f64,
            files: u32::try_from(files.len()).unwrap_or(u32::MAX),
        }
    }

    pub fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }
}

/// `/{source}/{z}/{x}/{y}` (an extension on `y` is ignored).
fn parse_path(path: &str) -> Option<TileRequest> {
    let mut parts = path.trim_start_matches('/').split('/');
    let source = parts.next()?.to_owned();
    let z: u32 = parts.next()?.parse().ok()?;
    let x: u32 = parts.next()?.parse().ok()?;
    let y: u32 = parts.next()?.split('.').next()?.parse().ok()?;
    if parts.next().is_some() || z > MAX_ZOOM {
        return None;
    }
    let tiles_per_side = 1u32 << z;
    let valid_source = !source.is_empty() && source.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    (valid_source && x < tiles_per_side && y < tiles_per_side).then_some(TileRequest { source, z, x, y })
}

/// A custom template must be HTTPS (or plain HTTP) and contain `{z}`, `{x}`, `{y}`.
pub fn is_valid_template(template: &str) -> bool {
    (template.starts_with("https://") || template.starts_with("http://"))
        && ["{z}", "{x}", "{y}"].iter().all(|p| template.contains(p))
}

fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn image(bytes: Vec<u8>) -> Response<Vec<u8>> {
    let content_type = image_type(&bytes).unwrap_or("application/octet-stream");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "max-age=86400")
        .body(bytes)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// A vector tile. It is on the disk already, and a deleted area must go.
fn vector(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-protobuf")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .body(bytes)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// The answer while the proxy is not set up yet.
pub fn unavailable() -> Response<Vec<u8>> {
    empty(StatusCode::SERVICE_UNAVAILABLE)
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Vec::new())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// A cached tile and how long ago it was fetched (its modification time).
async fn read_cached(file: &Path) -> Option<(Vec<u8>, Duration)> {
    let bytes = tokio::fs::read(file).await.ok()?;
    let age = tokio::fs::metadata(file)
        .await
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or_default();
    Some((bytes, age))
}

/// Every cached file: `(path, size, fetched at)`.
fn cache_files(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                let used = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                out.push((entry.path(), meta.len(), used));
            }
        }
    }
    out
}

/// Deletes the longest-cached tiles until the cache fits its cap. Tiles in
/// use are re-fetched now and then (OSM weekly), which keeps them young.
fn prune_cache(dir: &Path, cap_bytes: u64) {
    let mut files = cache_files(dir);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= cap_bytes {
        return;
    }
    let target = (cap_bytes as f64 * PRUNE_TARGET) as u64;
    files.sort_by_key(|f| f.2);
    let mut removed = 0;
    for (path, size, _) in files {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
            removed += 1;
        }
    }
    tracing::info!(removed, bytes = total, "tile cache pruned");
}

/// 64-bit FNV-1a: a stable, dependency-free hash for cache folder names.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tile_paths() {
        assert_eq!(
            parse_path("/osm/15/17892/11125"),
            Some(TileRequest {
                source: "osm".into(),
                z: 15,
                x: 17892,
                y: 11125
            })
        );
        assert_eq!(parse_path("/s2-2016/3/1/2.jpg").map(|r| r.y), Some(2));
        assert_eq!(parse_path("/osm/2/4/0"), None, "x outside the zoom level");
        assert_eq!(parse_path("/../etc/1/0/0"), None, "no path tricks");
        assert_eq!(parse_path("/osm/23/0/0"), None);
        assert_eq!(parse_path("/osm/1/0/0/extra"), None);
    }

    #[tokio::test]
    async fn serves_the_offline_map() {
        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(dir.path().join("maps")));
        let tiles = Tiles::new(dir.path().join("tiles"), library, &Settings::default());
        let world = tiles.serve("/offline/0/0/0").await;
        assert_eq!(world.status(), StatusCode::OK);
        assert_ne!(&world.body()[..2], [0x1F, 0x8B], "unpacked, the map does not");
        assert_eq!(world.headers()[header::CACHE_CONTROL], "no-store");
        for missing in ["/offline/6/0/0", "/offline/15/17892/11221", "/offline/22/0/0"] {
            assert_eq!(tiles.serve(missing).await.status(), StatusCode::NOT_FOUND);
        }
    }

    #[test]
    fn checks_custom_templates() {
        assert!(is_valid_template(
            "https://api.example.com/{z}/{x}/{y}.png?key=abc"
        ));
        assert!(!is_valid_template("https://api.example.com/{z}/{x}.png"));
        assert!(!is_valid_template("file:///etc/{z}/{x}/{y}"));
    }

    #[test]
    fn recognises_images_only() {
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF]), Some("image/jpeg"));
        assert_eq!(image_type(b"\x89PNG\r\n"), Some("image/png"));
        assert_eq!(image_type(b"<html>error</html>"), None);
    }

    #[test]
    fn prunes_oldest_tiles_first() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("a/1/0/0");
        let new = dir.path().join("a/1/0/1");
        whole_file::write(&old, &[0u8; 600]).unwrap();
        whole_file::write(&new, &[0u8; 600]).unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        prune_cache(dir.path(), 1000);
        assert!(!old.exists(), "oldest goes first");
        assert!(new.exists());
    }

    #[tokio::test]
    async fn reports_the_age_of_cached_tiles() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("osm/1/0/0");
        whole_file::write(&file, b"\x89PNG").unwrap();
        let week_ago = SystemTime::now() - OSM_REFRESH - Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(week_ago)
            .unwrap();
        let (bytes, age) = read_cached(&file).await.unwrap();
        assert_eq!(bytes, b"\x89PNG");
        assert!(age > OSM_REFRESH, "an OSM tile older than a week is refreshed");
        assert!(read_cached(&dir.path().join("osm/1/0/1")).await.is_none());
    }

    #[test]
    fn concurrent_writes_of_one_tile_both_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("osm/1/0/0");
        std::thread::scope(|scope| {
            let a = scope.spawn(|| whole_file::write(&file, &[1u8; 4096]));
            let b = scope.spawn(|| whole_file::write(&file, &[2u8; 4096]));
            a.join().unwrap().unwrap();
            b.join().unwrap().unwrap();
        });
        assert_eq!(std::fs::read(&file).unwrap().len(), 4096);
        let leftovers = std::fs::read_dir(dir.path().join("osm/1/0")).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary files are left behind");
    }

    #[test]
    fn custom_cache_folders_follow_the_url() {
        assert_ne!(fnv1a(b"https://a/{z}/{x}/{y}"), fnv1a(b"https://b/{z}/{x}/{y}"));
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
    }
}
