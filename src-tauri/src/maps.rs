//! Offline maps (ADR 0019): measuring and downloading areas, and the list of
//! them.
//!
//! The areas come out of Protomaps' daily build of OpenStreetMap, or out of
//! another PMTiles file the user names in Preferences. Only byte ranges are
//! read, once per area; the map itself never loads anything from there.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use gcs_maps::MapError;
use gcs_maps::library::Library;
use gcs_maps::remote::{ByteRange, Remote, Source, TileData};
use gcs_types::{
    MapAreaError, MapAreaEstimate, MapBounds, MapDownload, MapEstimateResult, OfflineMaps, Settings,
};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::{mpsc, watch};

use crate::error::AppError;
use crate::logs::blocking;

/// Protomaps' list of its daily builds, and where they are. About the last
/// seven days are kept (docs.protomaps.com/basemaps/downloads).
const BUILDS_LIST: &str = "https://build-metadata.protomaps.dev/builds.json";
const BUILDS: &str = "https://build.protomaps.com/";
/// The list has some 10 kB.
const MAX_LIST_BYTES: usize = 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Without any data for this long, a read failed. There is no limit for the
/// whole read: 2 MB take long over a phone in the field.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the publisher's file stays open, with the directories it already
/// sent. Longer than setting up one area, shorter than its days online.
const KEEP_OPEN: Duration = Duration::from_secs(3600);
/// Downloaded parts that may wait for the disk.
const WRITE_QUEUE: usize = 4;
const MAX_NAME_CHARS: usize = 60;

/// The publisher's file on its web server.
#[derive(Debug)]
struct HttpMap {
    client: reqwest::Client,
    url: String,
    /// What the first answer said; every other must say the same.
    version: OnceLock<Version>,
}

#[derive(Debug, PartialEq, Eq)]
struct Version {
    etag: Option<String>,
    total_bytes: Option<String>,
}

fn network(error: impl std::fmt::Display) -> MapError {
    MapError::Network(error.to_string())
}

impl Source for HttpMap {
    async fn read(&self, range: ByteRange) -> Result<Bytes, MapError> {
        let last = range.start + range.length - 1;
        let mut request = self
            .client
            .get(&self.url)
            .header(header::RANGE, format!("bytes={}-{last}", range.start));
        let known = self.version.get();
        // A weak ETag never matches (RFC 9110, 13.1.1).
        if let Some(etag) = known.and_then(|v| v.etag.as_ref())
            && !etag.starts_with("W/")
        {
            request = request.header(header::IF_MATCH, etag);
        }
        let mut response = request.send().await.map_err(|e| {
            // An address that can't be asked at all; trying again won't help.
            if e.is_builder() {
                MapError::BadSource(e.to_string())
            } else {
                network(e)
            }
        })?;
        match response.status() {
            StatusCode::PARTIAL_CONTENT => {}
            StatusCode::OK => {
                return Err(MapError::BadSource("the server sends only whole files".into()));
            }
            StatusCode::PRECONDITION_FAILED | StatusCode::NOT_FOUND if known.is_some() => {
                return Err(MapError::SourceChanged);
            }
            status
                if status.is_server_error()
                    || status == StatusCode::TOO_MANY_REQUESTS
                    || status == StatusCode::REQUEST_TIMEOUT =>
            {
                return Err(network(format!("HTTP {status}")));
            }
            status => return Err(MapError::BadSource(format!("HTTP {status}"))),
        }
        let text = |name| {
            let value = response.headers().get(name).and_then(|v| v.to_str().ok());
            value.map(str::to_owned)
        };
        let place = text(header::CONTENT_RANGE);
        if !place
            .as_deref()
            .is_some_and(|p| p.starts_with(&format!("bytes {}-", range.start)))
        {
            return Err(MapError::BadSource("the server sent another part".into()));
        }
        let version = Version {
            etag: text(header::ETAG),
            total_bytes: place.and_then(|p| p.split_once('/').map(|(_, total)| total.to_owned())),
        };
        if *self.version.get_or_init(|| Version {
            etag: version.etag.clone(),
            total_bytes: version.total_bytes.clone(),
        }) != version
        {
            return Err(MapError::SourceChanged);
        }
        let wanted = usize::try_from(range.length).map_err(network)?;
        let mut data = BytesMut::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if data.len() + chunk.len() > wanted {
                return Err(MapError::BadSource("the server sent too much".into()));
            }
            data.extend_from_slice(&chunk);
        }
        Ok(data.freeze())
    }
}

#[derive(Debug, Deserialize)]
struct Build {
    key: String,
}

/// The newest daily build: they are named by day, like `20261222.pmtiles`.
fn newest_build(list: &[u8]) -> Result<String, MapError> {
    let builds: Vec<Build> =
        serde_json::from_slice(list).map_err(|e| MapError::BadSource(format!("list of maps: {e}")))?;
    builds
        .into_iter()
        .map(|b| b.key)
        .filter(|key| {
            key.strip_suffix(".pmtiles")
                .is_some_and(|day| day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit()))
        })
        .max()
        .ok_or_else(|| MapError::BadSource("no map in the list".into()))
}

/// The publisher's file while it is open.
#[derive(Debug)]
struct OpenMap {
    /// `None`: Protomaps' newest build.
    address: Option<String>,
    since: Instant,
    remote: Arc<Remote<HttpMap>>,
}

#[derive(Debug)]
struct Inner {
    library: Arc<Library>,
    client: Result<reqwest::Client, String>,
    /// Another file than Protomaps' daily build, from the settings.
    address: Mutex<Option<String>>,
    open: tokio::sync::Mutex<Option<OpenMap>>,
    state: watch::Sender<OfflineMaps>,
    cancel: watch::Sender<bool>,
}

/// Offline maps, shared by the commands and the running download.
#[derive(Debug, Clone)]
pub struct Maps(Arc<Inner>);

/// What the thread that writes the area's file gets.
enum Write {
    Tiles(Vec<TileData>),
    /// Everything has arrived. Without it the file is thrown away.
    Finish,
}

/// How a download ended early.
enum Stop {
    Cancelled,
    Failed(MapError),
}

impl From<MapError> for Stop {
    fn from(error: MapError) -> Self {
        Self::Failed(error)
    }
}

impl Maps {
    pub fn new(dir: PathBuf, settings: &Settings) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(crate::identity::USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            // The tests bring their own server.
            .https_only(!cfg!(test))
            .build();
        if let Err(err) = &client {
            tracing::error!(%err, "map HTTP client setup failed");
        }
        let library = Arc::new(Library::open(dir));
        let state = OfflineMaps {
            areas: library.areas(),
            revision: 0,
            download: MapDownload::Idle,
        };
        let maps = Self(Arc::new(Inner {
            library,
            client: client.map_err(|e| e.to_string()),
            address: Mutex::default(),
            open: tokio::sync::Mutex::default(),
            state: watch::channel(state).0,
            cancel: watch::channel(false).0,
        }));
        maps.apply(settings);
        maps
    }

    /// The maps on this computer, for the tile proxy.
    pub fn library(&self) -> Arc<Library> {
        self.0.library.clone()
    }

    pub fn watch(&self) -> watch::Receiver<OfflineMaps> {
        self.0.state.subscribe()
    }

    /// Takes the address of the publisher's file from new settings.
    pub fn apply(&self, settings: &Settings) {
        let address = settings.map_areas_url.as_deref().map(str::trim);
        *self.0.address.lock().unwrap_or_else(PoisonError::into_inner) =
            address.filter(|a| !a.is_empty()).map(str::to_owned);
    }

    async fn remote(&self) -> Result<Arc<Remote<HttpMap>>, MapError> {
        let address = self
            .0
            .address
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut open = self.0.open.lock().await;
        if let Some(open) = &*open
            && open.address == address
            && open.since.elapsed() < KEEP_OPEN
        {
            return Ok(open.remote.clone());
        }
        let client = self.0.client.as_ref().map_err(network)?;
        let url = match &address {
            Some(address) => address.clone(),
            None => format!("{BUILDS}{}", newest_build(&builds_list(client).await?)?),
        };
        tracing::info!(%url, "opening the map to cut areas from");
        let remote = Remote::open(HttpMap {
            client: client.clone(),
            url,
            version: OnceLock::new(),
        });
        let remote = Arc::new(remote.await?);
        *open = Some(OpenMap {
            address,
            since: Instant::now(),
            remote: remote.clone(),
        });
        Ok(remote)
    }

    /// Opens the publisher's file anew next time, if this one is gone.
    async fn forget_replaced<T>(&self, result: Result<T, MapError>) -> Result<T, MapError> {
        if matches!(result, Err(MapError::SourceChanged)) {
            *self.0.open.lock().await = None;
        }
        result
    }

    async fn estimate(&self, bounds: MapBounds) -> Result<MapAreaEstimate, MapError> {
        // Without a request for what is no area or far too large.
        gcs_maps::area::tile_ids(&bounds)?;
        let plan = match self.remote().await {
            Ok(remote) => remote.plan(&bounds).await,
            Err(error) => Err(error),
        };
        let plan = self.forget_replaced(plan).await?;
        let library = self.library();
        let tiles_bytes = plan.tiles_bytes;
        let (free_bytes, space) =
            on_disk(move || Ok((library.free_bytes(), library.check_space(tiles_bytes)))).await?;
        let problem = if plan.fits_limit() {
            space.err()
        } else {
            Some(MapError::TooLarge)
        };
        Ok(MapAreaEstimate {
            bytes: tiles_bytes as f64,
            free_bytes: free_bytes.map(|b| b as f64),
            problem: problem.map(Into::into),
        })
    }

    /// Takes the one download there may be.
    fn begin(&self, name: &str) -> Result<(), MapAreaError> {
        let begun = self.0.state.send_if_modified(|state| {
            let free = !matches!(state.download, MapDownload::Running { .. });
            if free {
                state.download = MapDownload::Running {
                    name: name.to_owned(),
                    done_bytes: 0.0,
                    total_bytes: None,
                };
                self.0.cancel.send_replace(false);
            }
            free
        });
        if begun { Ok(()) } else { Err(MapAreaError::Busy) }
    }

    /// Downloads an area and reports how it goes.
    async fn run(&self, name: String, bounds: MapBounds) {
        let download = match self.download(&name, bounds).await {
            Ok(()) => MapDownload::Done { name },
            Err(Stop::Cancelled) => MapDownload::Cancelled { name },
            Err(Stop::Failed(error)) => {
                tracing::warn!(%error, "map area not downloaded");
                MapDownload::Failed {
                    name,
                    error: error.into(),
                }
            }
        };
        self.0.state.send_modify(|state| state.download = download);
    }

    async fn download(&self, name: &str, bounds: MapBounds) -> Result<(), Stop> {
        let mut cancel = self.0.cancel.subscribe();
        let (parts, waiting) = mpsc::channel(WRITE_QUEUE);
        let mut writer = None;
        let fetched = tokio::select! {
            fetched = self.fetch(name, bounds, &parts, waiting, &mut writer) => Some(fetched),
            // The sender lives as long as `self`.
            _ = cancel.wait_for(|cancel| *cancel) => None,
        };
        let fetched = match fetched {
            Some(fetched) => self.forget_replaced(fetched).await.map_err(Stop::from),
            None => Err(Stop::Cancelled),
        };
        // From here on the area is complete, and it is too late to cancel.
        if fetched.is_ok() {
            // An error here means that the writer gave up; it says why below.
            let _ = parts.send(Write::Finish).await;
        }
        drop(parts);
        // Waits until the file is in its place, or gone.
        let written = match writer {
            Some(writer) => writer.await.map_err(|e| MapError::File(e.to_string()))?,
            None => Ok(()),
        };
        match fetched {
            // The writer's error is the cause, if it is why the parts stopped.
            Err(Stop::Failed(MapError::File(_))) => written.map_err(Stop::from),
            Err(stop) => Err(stop),
            Ok(()) => {
                written?;
                self.publish_areas();
                Ok(())
            }
        }
    }

    /// Everything a cancel may stop. The parts go to a thread that writes.
    async fn fetch(
        &self,
        name: &str,
        bounds: MapBounds,
        parts: &mpsc::Sender<Write>,
        waiting: mpsc::Receiver<Write>,
        writer: &mut Option<tokio::task::JoinHandle<Result<(), MapError>>>,
    ) -> Result<(), MapError> {
        let remote = self.remote().await?;
        let plan = remote.plan(&bounds).await?;
        if !plan.fits_limit() {
            return Err(MapError::TooLarge);
        }
        let library = self.library();
        let tiles_bytes = plan.tiles_bytes;
        on_disk(move || library.check_space(tiles_bytes)).await?;
        tracing::info!(tiles_bytes, requests = plan.requests(), "downloading a map area");

        let library = self.library();
        let owned_name = name.to_owned();
        *writer = Some(tokio::task::spawn_blocking(move || {
            write(&library, &owned_name, bounds, waiting)
        }));
        let progress = |done_bytes: u64| {
            self.0.state.send_modify(|state| {
                state.download = MapDownload::Running {
                    name: name.to_owned(),
                    done_bytes: done_bytes as f64,
                    total_bytes: Some(tiles_bytes as f64),
                };
            });
        };
        progress(0);
        remote
            .download(&plan, |tiles, done_bytes| async move {
                let sent = parts.send(Write::Tiles(tiles)).await;
                sent.map_err(|_| MapError::File("the file cannot be written".into()))?;
                progress(done_bytes);
                Ok(())
            })
            .await
    }

    async fn delete(&self, id: String) -> Result<(), MapError> {
        let library = self.library();
        on_disk(move || library.delete(&id)).await?;
        self.publish_areas();
        Ok(())
    }

    /// Reads the list while it holds the state, so that of two changes at the
    /// same time the later one is what stays.
    fn publish_areas(&self) {
        self.0.state.send_modify(|state| {
            state.areas = self.0.library.areas();
            state.revision += 1;
        });
    }
}

/// Writes an area's file. Ended before [`Write::Finish`], it leaves nothing.
fn write(
    library: &Library,
    name: &str,
    bounds: MapBounds,
    mut parts: mpsc::Receiver<Write>,
) -> Result<(), MapError> {
    let mut area = library.new_area(name, bounds)?;
    while let Some(part) = parts.blocking_recv() {
        match part {
            Write::Tiles(tiles) => area.write(&tiles)?,
            Write::Finish => return library.add(area).map(|_| ()),
        }
    }
    Ok(())
}

async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, MapError> + Send + 'static,
) -> Result<T, MapError> {
    blocking(work).await.map_err(|e| MapError::File(e.to_string()))?
}

async fn builds_list(client: &reqwest::Client) -> Result<Vec<u8>, MapError> {
    let mut response = client.get(BUILDS_LIST).send().await.map_err(network)?;
    if !response.status().is_success() {
        return Err(network(format!("list of maps: HTTP {}", response.status())));
    }
    let mut list = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if list.len() + chunk.len() > MAX_LIST_BYTES {
            return Err(MapError::BadSource("the list of maps is too long".into()));
        }
        list.extend_from_slice(&chunk);
    }
    Ok(list)
}

/// Asks the publisher how much an area would be to download.
#[tauri::command]
pub async fn map_area_estimate(
    maps: State<'_, Maps>,
    bounds: MapBounds,
) -> Result<MapEstimateResult, AppError> {
    Ok(match maps.estimate(bounds).await {
        Ok(estimate) => MapEstimateResult::Done { estimate },
        Err(error) => {
            tracing::debug!(%error, "map area not measured");
            MapEstimateResult::Failed { error: error.into() }
        }
    })
}

/// Starts to download an area. Returns why it did not start; how it goes
/// comes through [`subscribe_maps`].
#[tauri::command]
pub fn map_area_download(maps: State<'_, Maps>, name: String, bounds: MapBounds) -> Option<MapAreaError> {
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    if let Err(error) = maps.begin(&name) {
        return Some(error);
    }
    let maps = maps.inner().clone();
    tauri::async_runtime::spawn(async move { maps.run(name, bounds).await });
    None
}

/// Stops the download. Nothing of the area is kept.
#[tauri::command]
pub fn map_area_cancel(maps: State<'_, Maps>) {
    maps.0.cancel.send_replace(true);
}

/// The user has seen how the download ended.
#[tauri::command]
pub fn map_area_dismiss(maps: State<'_, Maps>) {
    maps.0.state.send_if_modified(|state| {
        let over = !matches!(state.download, MapDownload::Running { .. } | MapDownload::Idle);
        if over {
            state.download = MapDownload::Idle;
        }
        over
    });
}

/// Deletes a downloaded area. Returns why it could not.
#[tauri::command]
pub async fn map_area_delete(maps: State<'_, Maps>, id: String) -> Result<Option<MapAreaError>, AppError> {
    let result = maps.delete(id).await;
    Ok(result
        .inspect_err(|error| tracing::warn!(%error, "map area not deleted"))
        .err()
        .map(Into::into))
}

/// Streams the areas and the download to the UI, starting with how it is now.
#[tauri::command]
pub fn subscribe_maps(maps: State<'_, Maps>, on_maps: Channel<OfflineMaps>) {
    let mut state = maps.0.state.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let current = state.borrow_and_update().clone();
            if on_maps.send(current).is_err() || state.changed().await.is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gcs_maps::fake::{AREA, FakeMap, tile_text};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    /// What the small map takes: its header, one leaf directory, its tiles.
    const HEADER_READS: usize = 1;
    const DIRECTORY_READS: usize = 1;

    /// What the server does from its `after`th answer on.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Trouble {
        None,
        /// Another build is in the file's place.
        Replaced,
        /// It takes requests and never answers.
        Silent,
        /// It does not know ranges.
        WholeFiles,
        /// It has another ETag, although it ignores `If-Match`.
        OtherEtag,
    }

    /// A web server with one map on it. Returns its address.
    async fn serve(trouble: Trouble, after: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/map.pmtiles", listener.local_addr().unwrap());
        let map = FakeMap::new().bytes();
        let answers = Arc::new(AtomicUsize::new(0));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, map.clone(), answers.clone(), trouble, after));
            }
        });
        address
    }

    async fn answer(
        mut stream: TcpStream,
        map: Bytes,
        answers: Arc<AtomicUsize>,
        trouble: Trouble,
        after: usize,
    ) {
        let mut head = Vec::new();
        while let Ok(byte) = stream.read_u8().await {
            head.push(byte);
            if !head.ends_with(b"\r\n\r\n") {
                continue;
            }
            let request = String::from_utf8(std::mem::take(&mut head))
                .unwrap()
                .to_lowercase();
            let count = answers.fetch_add(1, Ordering::Relaxed);
            let trouble = if count >= after { trouble } else { Trouble::None };
            let range = request.split("range: bytes=").nth(1).unwrap();
            let (first, rest) = range.split_once('-').unwrap();
            let first: usize = first.parse().unwrap();
            let last: usize = rest.lines().next().unwrap().parse().unwrap();
            let part = map.slice(first..=last.min(map.len() - 1));
            if count > 0 {
                assert!(request.contains("if-match: \"one\""), "{request}");
            }
            let (status, etag) = match trouble {
                Trouble::None => ("206 Partial Content", "\"one\""),
                Trouble::OtherEtag => ("206 Partial Content", "\"two\""),
                Trouble::WholeFiles => ("200 OK", "\"one\""),
                Trouble::Replaced => ("412 Precondition Failed", "\"two\""),
                Trouble::Silent => std::future::pending().await,
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nETag: {etag}\r\nContent-Length: {}\r\nContent-Range: bytes {first}-{last}/{}\r\n\r\n",
                part.len(),
                map.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            // The client may be gone by now.
            if stream.write_all(&part).await.is_err() {
                break;
            }
        }
    }

    fn maps(dir: &std::path::Path, address: String) -> Maps {
        let settings = Settings {
            map_areas_url: Some(address),
            ..Settings::default()
        };
        Maps::new(dir.to_owned(), &settings)
    }

    fn state(maps: &Maps) -> OfflineMaps {
        maps.0.state.borrow().clone()
    }

    fn files(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir).map_or(0, Iterator::count)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn downloads_an_area_and_shows_it() {
        let dir = tempfile::tempdir().unwrap();
        let maps = maps(dir.path(), serve(Trouble::None, 0).await);
        let estimate = maps.estimate(AREA).await.unwrap();
        assert_eq!(estimate.problem, None);

        maps.begin("Canberra").unwrap();
        assert_eq!(maps.begin("Praha"), Err(MapAreaError::Busy));
        maps.run("Canberra".into(), AREA).await;
        let state = state(&maps);
        assert_eq!(
            state.download,
            MapDownload::Done {
                name: "Canberra".into()
            }
        );
        assert_eq!((state.revision, state.areas.len()), (1, 1));
        assert!(state.areas[0].bytes > estimate.bytes);
        let id = gcs_maps::area::tile_ids(&AREA).unwrap()[100];
        let tile = pmtiles::TileCoord::from(id);
        let data = maps.library().tile(tile.z(), tile.x(), tile.y()).unwrap();
        assert_eq!(data, tile_text(id).as_bytes());

        maps.delete(state.areas[0].id.clone()).await.unwrap();
        assert_eq!((maps.library().areas().len(), files(dir.path())), (0, 0));
        maps.begin("Praha").unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancelled_download_leaves_nothing() {
        // Silent from the header, the directories, or the tiles on.
        for after in [0, HEADER_READS, HEADER_READS + DIRECTORY_READS] {
            let dir = tempfile::tempdir().unwrap();
            let maps = maps(dir.path(), serve(Trouble::Silent, after).await);
            maps.begin("Canberra").unwrap();
            let running = tokio::spawn({
                let maps = maps.clone();
                async move { maps.run("Canberra".into(), AREA).await }
            });
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(!running.is_finished());
            maps.0.cancel.send_replace(true);
            running.await.unwrap();
            let state = state(&maps);
            assert_eq!(
                state.download,
                MapDownload::Cancelled {
                    name: "Canberra".into()
                }
            );
            assert_eq!((state.revision, files(dir.path())), (0, 0), "after {after}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn never_mixes_two_versions_of_the_map() {
        for (trouble, after) in [
            (Trouble::Replaced, HEADER_READS),
            (Trouble::Replaced, HEADER_READS + DIRECTORY_READS),
            (Trouble::OtherEtag, HEADER_READS + DIRECTORY_READS),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let maps = maps(dir.path(), serve(trouble, after).await);
            maps.begin("Canberra").unwrap();
            maps.run("Canberra".into(), AREA).await;
            let error = MapAreaError::SourceChanged;
            let name = "Canberra".into();
            assert_eq!(state(&maps).download, MapDownload::Failed { name, error });
            assert_eq!(files(dir.path()), 0);
            assert!(maps.0.open.lock().await.is_none(), "opened anew next time");
        }
    }

    #[tokio::test]
    async fn a_server_without_ranges_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let maps = maps(dir.path(), serve(Trouble::WholeFiles, 0).await);
        assert!(matches!(maps.estimate(AREA).await, Err(MapError::BadSource(_))));
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_written_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let in_the_way = dir.path().join("maps");
        std::fs::write(&in_the_way, b"a file, not a folder").unwrap();
        let maps = maps(&in_the_way, serve(Trouble::None, 0).await);
        maps.begin("Canberra").unwrap();
        maps.run("Canberra".into(), AREA).await;
        assert!(matches!(
            state(&maps).download,
            MapDownload::Failed {
                error: MapAreaError::File { .. },
                ..
            }
        ));
    }

    #[test]
    fn finds_the_newest_build() {
        let list = br#"[{"key":"20261221.pmtiles","size":1},{"key":"20261222.pmtiles"},
            {"key":"20261219.pmtiles"},{"key":"v4.pmtiles"},{"key":"../20261223.pmtiles"}]"#;
        assert_eq!(newest_build(list).unwrap(), "20261222.pmtiles");
        assert!(newest_build(b"[]").is_err());
        assert!(newest_build(b"<html>").is_err());
    }

    /// Against the real server; about 16 MB. Run by hand:
    /// `cargo test -p dronesail-gcs --lib protomaps -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads from Protomaps"]
    #[allow(clippy::print_stderr)]
    async fn protomaps_has_the_area() {
        let dir = tempfile::tempdir().unwrap();
        let maps = maps(dir.path(), String::new());
        let start = Instant::now();
        let estimate = maps.estimate(AREA).await.unwrap();
        let measured = start.elapsed();
        maps.begin("Canberra").unwrap();
        maps.run("Canberra".into(), AREA).await;
        let state = state(&maps);
        assert_eq!(
            state.download,
            MapDownload::Done {
                name: "Canberra".into()
            }
        );
        let took = start.elapsed() - measured;
        let on_disk = state.areas[0].bytes;
        eprintln!("{estimate:?} in {measured:?}, {on_disk} bytes on the disk in {took:?}");
        assert!(maps.library().tile(15, 17892, 11221).unwrap().len() > 1000);
    }
}
