//! Firmware (ADR 0017): ArduPilot's list and files, and flashing a board.
//!
//! Files come only from firmware.ardupilot.org over HTTPS, and only releases
//! of its list can be asked for. What is flashed is the file the pilot
//! confirmed, kept here in memory and named by a number.

use std::future::Future;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gcs_core::GcsHandle;
use gcs_firmware::apj::Apj;
use gcs_firmware::flash::{self, Job, SerialPorts};
use gcs_firmware::manifest::{self, Catalog, MANIFEST_URL, SERVER};
use gcs_types::{
    ActionResult, ActionUnavailable, FirmwareError, FirmwareFile, FirmwareFileResult, FirmwareList,
    FirmwareListResult, FirmwareMismatch, FirmwareRelease, FlashError, FlashRequest, FlashStage, FlashStatus,
    GcsSnapshot, LinkConfig, LinkId, LinkInfo, LinkRequest, SerialPortHint, SerialPortInfo, VehicleAction,
    VehicleInfo,
};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::watch;

use crate::download::{self, DownloadError, body};
use crate::error::AppError;
use crate::gcs::Gcs;
use crate::logs::blocking;
use crate::plan_io::{file_name, into_path};
use crate::updates::Updates;
use crate::whole_file;

/// The list is about 2 MB, a firmware file 1 to 3 MB.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_LIST_BYTES: u32 = 32 * 1024 * 1024;
const MAX_FILE_BYTES: u32 = 32 * 1024 * 1024;
/// The unpacked list has about 90 MB.
const MAX_UNPACKED_LIST_BYTES: u64 = 1024 * 1024 * 1024;
const CACHE_FILE: &str = "list.json.gz";
/// Changes when [`Saved`] does; an older cache is then downloaded again.
const CACHE_FORMAT: u32 = 1;

/// The list as kept in the cache.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Saved {
    format: u32,
    fetched_unix_s: f64,
    etag: Option<String>,
    catalog: Catalog,
}

/// A firmware file that passed its checks.
#[derive(Debug, Clone)]
struct Prepared {
    file: FirmwareFile,
    apj: Arc<Apj>,
}

#[derive(Debug)]
pub struct Firmware {
    dir: PathBuf,
    /// No client at all rather than one that follows redirects.
    client: Result<reqwest::Client, String>,
    list: Mutex<Option<Arc<Saved>>>,
    prepared: Mutex<(u32, Option<Prepared>)>,
    status: watch::Sender<FlashStatus>,
    cancel: watch::Sender<bool>,
}

fn network(message: impl std::fmt::Display) -> FirmwareError {
    FirmwareError::Network {
        message: message.to_string(),
    }
}

fn file_error(error: impl std::fmt::Display) -> FirmwareError {
    FirmwareError::File {
        message: error.to_string(),
    }
}

impl From<DownloadError> for FirmwareError {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::NotPublished => Self::NotPublished,
            DownloadError::TooLarge { max_bytes } => Self::TooLarge { max_bytes },
            DownloadError::Network { message } => Self::Network { message },
        }
    }
}

impl Firmware {
    pub fn new(dir: PathBuf) -> Self {
        let client = download::client(DOWNLOAD_TIMEOUT);
        if let Err(err) = &client {
            tracing::error!(%err, "firmware HTTP client setup failed");
        }
        Self {
            dir,
            client: client.map_err(|e| e.to_string()),
            list: Mutex::new(None),
            prepared: Mutex::new((0, None)),
            status: watch::channel(FlashStatus::Idle).0,
            cancel: watch::channel(false).0,
        }
    }

    fn client(&self) -> Result<&reqwest::Client, FirmwareError> {
        self.client.as_ref().map_err(network)
    }

    /// Follows the flash. It says `Running` before any link is closed for it.
    pub fn watch(&self) -> watch::Receiver<FlashStatus> {
        self.status.subscribe()
    }

    pub fn is_flashing(&self) -> bool {
        matches!(*self.status.borrow(), FlashStatus::Running { .. })
    }

    /// The list from memory, else from the cache. `None`: never downloaded.
    async fn saved(&self) -> Option<Arc<Saved>> {
        let remembered = self.list.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if remembered.is_some() {
            return remembered;
        }
        let path = self.dir.join(CACHE_FILE);
        let saved = blocking(move || read_cache(&path)).await.ok()??;
        Some(self.remember(saved))
    }

    fn remember(&self, saved: Saved) -> Arc<Saved> {
        let saved = Arc::new(saved);
        *self.list.lock().unwrap_or_else(PoisonError::into_inner) = Some(saved.clone());
        saved
    }

    /// Downloads the list, unless the one here is still the newest.
    async fn update(&self) -> Result<Arc<Saved>, FirmwareError> {
        let old = self.saved().await;
        let mut request = self.client()?.get(MANIFEST_URL);
        if let Some(etag) = old.as_ref().and_then(|s| s.etag.as_ref()) {
            request = request.header(reqwest::header::IF_NONE_MATCH, etag);
        }
        let response = request.send().await.map_err(network)?;
        let fetched_unix_s = unix_now();
        let saved = match old {
            Some(old) if response.status() == reqwest::StatusCode::NOT_MODIFIED => Saved {
                fetched_unix_s,
                ..(*old).clone()
            },
            _ => {
                let etag = response
                    .headers()
                    .get(reqwest::header::ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                let gz = body(response, MAX_LIST_BYTES).await?;
                let catalog = blocking(move || {
                    let json = flate2::read::GzDecoder::new(&gz[..]).take(MAX_UNPACKED_LIST_BYTES);
                    manifest::read(json).map_err(|e| e.to_string())
                })
                .await
                .map_err(file_error)?
                .map_err(|message| FirmwareError::BadList { message })?;
                Saved {
                    format: CACHE_FORMAT,
                    fetched_unix_s,
                    etag,
                    catalog,
                }
            }
        };
        tracing::info!(boards = saved.catalog.boards.len(), "firmware list updated");
        let saved = self.remember(saved);
        let (path, copy) = (self.dir.join(CACHE_FILE), saved.clone());
        // Without a cache the list is still there until the app closes.
        match blocking(move || write_cache(&path, &copy)).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => tracing::warn!(%err, "firmware list not cached"),
            Err(err) => tracing::warn!(%err, "firmware list not cached"),
        }
        Ok(saved)
    }

    async fn download(&self, path: &str) -> Result<FirmwareFile, FirmwareError> {
        let saved = self.saved().await.ok_or(FirmwareError::NotListed)?;
        let release = saved
            .catalog
            .release(path)
            .cloned()
            .ok_or(FirmwareError::NotListed)?;
        let url = format!("{SERVER}{}", release.path);
        tracing::info!(%url, "downloading firmware");
        let response = self.client()?.get(&url).send().await.map_err(network)?;
        let bytes = body(response, MAX_FILE_BYTES).await?;
        let name = release.path.rsplit('/').next().unwrap_or_default().to_owned();
        self.prepare(name, bytes, Some(release)).await
    }

    async fn open(&self, path: &Path) -> Result<FirmwareFile, FirmwareError> {
        let size = tokio::fs::metadata(path).await.map_err(file_error)?.len();
        if size > u64::from(MAX_FILE_BYTES) {
            return Err(FirmwareError::TooLarge {
                max_bytes: MAX_FILE_BYTES,
            });
        }
        let bytes = tokio::fs::read(path).await.map_err(file_error)?;
        self.prepare(file_name(path), bytes, None).await
    }

    /// Checks a file and keeps it for the flash.
    async fn prepare(
        &self,
        file_name: String,
        bytes: Vec<u8>,
        release: Option<FirmwareRelease>,
    ) -> Result<FirmwareFile, FirmwareError> {
        let apj = blocking(move || Apj::parse(&bytes))
            .await
            .map_err(file_error)?
            .map_err(|problem| FirmwareError::BadFile { problem })?;
        if let Some(release) = &release {
            matches_release(&apj, release)?;
        }
        let mut prepared = self.prepared.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_flashing() {
            return Err(FirmwareError::Flashing);
        }
        prepared.0 = prepared.0.wrapping_add(1);
        let file = FirmwareFile {
            id: prepared.0,
            file_name,
            board_id: apj.board_id,
            board_name: apj.board_name.clone(),
            git_sha: apj.git_sha.clone(),
            image_bytes: apj.image_bytes,
            ext_image_bytes: apj.ext_image_bytes,
            release,
        };
        tracing::info!(file = %file.file_name, board_id = file.board_id, git_sha = ?file.git_sha, "firmware ready");
        prepared.1 = Some(Prepared {
            file: file.clone(),
            apj: Arc::new(apj),
        });
        Ok(file)
    }

    /// Takes the one flash there may be, with the file the pilot confirmed.
    fn begin(&self, request: &FlashRequest) -> Result<Arc<Apj>, FlashError> {
        let prepared = self.prepared.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_flashing() {
            return Err(FlashError::Busy);
        }
        let apj = prepared
            .1
            .as_ref()
            .filter(|p| p.file.id == request.file_id)
            .map(|p| p.apj.clone())
            .ok_or(FlashError::NoFirmware)?;
        self.cancel.send_replace(false);
        self.status.send_replace(FlashStatus::Running {
            dry_run: request.dry_run,
            stage: FlashStage::WaitingForBoard,
            percent: None,
            replug: false,
            board: None,
            can_cancel: true,
        });
        Ok(apj)
    }
}

/// ArduPilot publishes no checksum. The file must at least be the one its
/// list describes: the same board, length and commit.
fn matches_release(apj: &Apj, release: &FirmwareRelease) -> Result<(), FirmwareError> {
    let what = if apj.board_id != release.board_id {
        FirmwareMismatch::BoardId
    } else if apj.image_bytes != release.image_bytes {
        FirmwareMismatch::Size
    } else if !apj
        .git_sha
        .as_ref()
        .is_some_and(|sha| sha.starts_with(&release.git_sha))
    {
        FirmwareMismatch::Version
    } else {
        return Ok(());
    };
    Err(FirmwareError::Mismatch { what })
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn read_cache(path: &Path) -> Option<Saved> {
    let gz = std::fs::read(path).ok()?;
    let mut json = Vec::new();
    let read = flate2::read::GzDecoder::new(&gz[..]).read_to_end(&mut json);
    let saved = read
        .map_err(|e| e.to_string())
        .and_then(|_| serde_json::from_slice::<Saved>(&json).map_err(|e| e.to_string()));
    match saved {
        Ok(saved) => Some(saved).filter(|s| s.format == CACHE_FORMAT),
        Err(err) => {
            tracing::warn!(%err, "cached firmware list unreadable");
            None
        }
    }
}

fn write_cache(path: &Path, saved: &Saved) -> io::Result<()> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&serde_json::to_vec(saved)?)?;
    whole_file::write(path, &gz.finish()?)
}

/// Closing the app would leave a board erased, or waiting in its bootloader.
pub fn keeps_app_open<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(firmware) = app.try_state::<Firmware>() else {
        return false;
    };
    // While the pilot is asked to plug a board in, none has been erased. One
    // may wait in its bootloader, but it starts its firmware again once its
    // power was off (USB and battery), with or without the app.
    let keeps = matches!(
        *firmware.status.borrow(),
        FlashStatus::Running { replug: false, .. }
    );
    if keeps {
        tracing::warn!("the app stays open until the flash is over");
    }
    keeps
}

// ---- the links around a flash ---------------------------------------------

/// What happens to the USB links before a flash.
#[derive(Debug, Default, PartialEq)]
struct Pause {
    /// To close now, and to open again afterwards.
    close: Vec<LinkId>,
    /// The vehicle on the board's port, to be sent into its bootloader, and
    /// the link to it.
    reboot: Option<(u8, LinkId)>,
}

fn serial_port(link: &LinkInfo) -> Option<&str> {
    match &link.config {
        LinkConfig::Serial { port, .. } => Some(port),
        _ => None,
    }
}

/// Every USB link lets go of its port: one that reconnects by itself would
/// take the board's port as soon as it is back. Radios are left alone, and so
/// is another vehicle that is armed.
fn plan_pause(
    snapshot: &GcsSnapshot,
    ports: &[SerialPortInfo],
    port: Option<&str>,
    firmware_board_id: u32,
) -> Result<Pause, FlashError> {
    let mut pause = Pause::default();
    let is_radio = |port: &str| {
        ports
            .iter()
            .any(|p| p.name == port && p.hint == Some(SerialPortHint::TelemetryRadio))
    };
    for link in &snapshot.links {
        let Some(link_port) = serial_port(link).filter(|p| !is_radio(p)) else {
            continue;
        };
        let heard = || snapshot.vehicles.iter().filter(|v| v.links.contains(&link.id));
        // Also one that has gone silent: it may still be flying.
        let armed = heard().any(|v| v.armed);
        let on_link: Vec<&VehicleInfo> = heard().filter(|v| !v.stale).collect();
        if port != Some(link_port) {
            if !armed {
                pause.close.push(link.id);
            }
            continue;
        }
        if armed {
            return Err(FlashError::Armed);
        }
        match on_link[..] {
            [] => pause.close.push(link.id),
            [vehicle] => {
                // Known before anything is touched.
                if let Some(board_id) = vehicle.board_id.filter(|id| *id != firmware_board_id) {
                    return Err(FlashError::WrongBoard {
                        board_id,
                        firmware_board_id,
                    });
                }
                pause.reboot = Some((vehicle.system_id, link.id));
            }
            [_, _, ..] => {
                return Err(FlashError::SeveralBoards {
                    count: on_link.len() as u32,
                });
            }
        }
    }
    Ok(pause)
}

/// Sends the vehicle into its bootloader and lets go of its port.
async fn reboot(gcs: GcsHandle, system_id: u8, link: LinkId) -> Result<(), FlashError> {
    let core = |e: gcs_core::DriverError| FlashError::Core {
        message: e.to_string(),
    };
    let result = gcs
        .vehicle_action(system_id, VehicleAction::RebootToBootloader { link })
        .await
        .map_err(core)?;
    tracing::info!(system_id, ?result, "restart into the bootloader");
    match result {
        // The answer comes just before the restart and can get lost with it.
        ActionResult::Accepted | ActionResult::TimedOut { .. } => {}
        ActionResult::Rejected { result, .. } => return Err(FlashError::RebootRefused { result }),
        ActionResult::Unavailable {
            reason: ActionUnavailable::Armed | ActionUnavailable::MotorTestRunning,
        } => return Err(FlashError::Armed),
        // Not heard any more: the board may still be found on its port.
        ActionResult::Unavailable { .. } => {}
    }
    gcs.close(link).map_err(core)
}

/// Runs one flash from the first look at the links to their return.
async fn run(
    gcs: GcsHandle,
    apj: Arc<Apj>,
    request: FlashRequest,
    status: watch::Sender<FlashStatus>,
    cancel: watch::Receiver<bool>,
) {
    let fail = |error| {
        tracing::warn!(?error, "flash not started");
        status.send_replace(FlashStatus::Failed {
            dry_run: request.dry_run,
            error,
            board: None,
            erased: false,
        });
    };
    // Without the list a radio could not be told from a board.
    let ports = blocking(gcs_proto::transport::list_serial_ports)
        .await
        .map_err(|e| e.to_string())
        .and_then(|ports| ports.map_err(|e| e.to_string()));
    let ports = match ports {
        Ok(ports) => ports,
        Err(message) => return fail(FlashError::NoPortList { message }),
    };
    let snapshot = gcs.subscribe().borrow().clone();
    let pause = match plan_pause(&snapshot, &ports, request.port.as_deref(), apj.board_id) {
        Ok(pause) => pause,
        Err(error) => return fail(error),
    };
    let paused: Vec<LinkInfo> = snapshot
        .links
        .into_iter()
        .filter(|l| pause.close.contains(&l.id) || pause.reboot.is_some_and(|(_, id)| id == l.id))
        .collect();
    for id in &pause.close {
        if let Err(err) = gcs.close(*id) {
            tracing::warn!(%err, id, "link not closed before the flash");
        }
    }
    let job = Job {
        firmware: apj,
        port: request.port.clone(),
        dry_run: request.dry_run,
    };
    let reboot = pause.reboot.map(|(id, link)| reboot(gcs.clone(), id, link));
    // The caller sees the end only once the links are back.
    let (progress, mut seen) = watch::channel(FlashStatus::Idle);
    let forward = async {
        while seen.changed().await.is_ok() {
            let now = seen.borrow_and_update().clone();
            if matches!(now, FlashStatus::Running { .. }) {
                status.send_replace(now);
            }
        }
    };
    let flash = async move { flash_board(job, reboot, progress, cancel).await };
    let (end, ()) = tokio::join!(flash, forward);
    tracing::info!(?end, "flash over");

    let erased = matches!(end, FlashStatus::Failed { erased: true, .. });
    let open: Vec<LinkId> = gcs.subscribe().borrow().links.iter().map(|l| l.id).collect();
    for link in paused {
        // Without firmware there is nothing to connect to, and the port must
        // stay free for the next try. A refused restart kept its link.
        let of_board = serial_port(&link) == request.port.as_deref();
        if (erased && of_board) || (of_board && refused(&end) && open.contains(&link.id)) {
            continue;
        }
        let again = LinkRequest {
            config: link.config,
            stream_profile: link.stream_profile,
            name: Some(link.name),
        };
        if let Err(err) = gcs.open_link(again) {
            tracing::warn!(%err, "link not opened again after the flash");
        }
    }
    status.send_replace(end);
}

fn refused(end: &FlashStatus) -> bool {
    matches!(
        end,
        FlashStatus::Failed {
            error: FlashError::Armed | FlashError::RebootRefused { .. },
            ..
        }
    )
}

/// Owns `progress`, so that whoever listens to it ends with the flash.
async fn flash_board(
    job: Job,
    reboot: Option<impl Future<Output = Result<(), FlashError>> + Send>,
    progress: watch::Sender<FlashStatus>,
    cancel: watch::Receiver<bool>,
) -> FlashStatus {
    flash::run(SerialPorts, job, reboot, &progress, cancel).await
}

// ---- commands -------------------------------------------------------------

fn list_of(saved: &Saved) -> FirmwareList {
    FirmwareList {
        fetched_unix_s: saved.fetched_unix_s,
        boards: saved.catalog.boards.clone(),
    }
}

/// ArduPilot's firmware list as last downloaded. Never downloads.
#[tauri::command]
pub async fn firmware_list(firmware: State<'_, Firmware>) -> Result<FirmwareListResult, AppError> {
    Ok(FirmwareListResult::Done {
        list: firmware.saved().await.map(|s| list_of(&s)),
    })
}

/// Downloads the list (the pilot asked for it).
#[tauri::command]
pub async fn firmware_list_update(firmware: State<'_, Firmware>) -> Result<FirmwareListResult, AppError> {
    Ok(match firmware.update().await {
        Ok(saved) => FirmwareListResult::Done {
            list: Some(list_of(&saved)),
        },
        Err(error) => {
            tracing::warn!(?error, "firmware list not updated");
            FirmwareListResult::Failed { error }
        }
    })
}

/// Everything published for one board: by vehicle, the newest first.
#[tauri::command]
pub async fn firmware_releases(
    firmware: State<'_, Firmware>,
    platform: String,
) -> Result<Vec<FirmwareRelease>, AppError> {
    Ok(firmware
        .saved()
        .await
        .map(|s| s.catalog.releases(&platform))
        .unwrap_or_default())
}

fn file_result(result: Result<FirmwareFile, FirmwareError>) -> FirmwareFileResult {
    match result {
        Ok(file) => FirmwareFileResult::Ready { file },
        Err(error) => {
            tracing::warn!(?error, "firmware not usable");
            FirmwareFileResult::Failed { error }
        }
    }
}

/// Downloads a release of the list and checks it.
#[tauri::command]
pub async fn firmware_download(
    firmware: State<'_, Firmware>,
    path: String,
) -> Result<FirmwareFileResult, AppError> {
    Ok(file_result(firmware.download(&path).await))
}

/// Shows an open dialog and checks the `.apj` file the pilot picks.
#[tauri::command]
pub async fn firmware_pick(
    app: AppHandle,
    firmware: State<'_, Firmware>,
    title: String,
) -> Result<FirmwareFileResult, AppError> {
    let dialog = app.dialog().file().set_title(title).add_filter("apj", &["apj"]);
    let Some(picked) = blocking(move || dialog.blocking_pick_file()).await? else {
        return Ok(FirmwareFileResult::Cancelled);
    };
    Ok(file_result(firmware.open(&into_path(picked)?).await))
}

/// Starts a flash, or a test run that stops before the erase. The UI has
/// shown the pilot the board and the file, and taken the confirmation, before
/// it calls this. Returns why it did not start; how it goes comes through
/// [`subscribe_flash`].
#[tauri::command]
pub fn firmware_flash(
    gcs: State<'_, Gcs>,
    firmware: State<'_, Firmware>,
    updates: State<'_, Updates>,
    request: FlashRequest,
) -> Option<FlashError> {
    tracing::info!(?request, "flash requested");
    // The app is about to start again.
    if updates.is_installing() {
        return Some(FlashError::Busy);
    }
    let apj = match firmware.begin(&request) {
        Ok(apj) => apj,
        Err(error) => return Some(error),
    };
    tauri::async_runtime::spawn(run(
        gcs.0.clone(),
        apj,
        request,
        firmware.status.clone(),
        firmware.cancel.subscribe(),
    ));
    None
}

/// Stops a flash that has not erased anything yet.
#[tauri::command]
pub fn firmware_flash_cancel(firmware: State<'_, Firmware>) {
    tracing::info!("flash cancel requested");
    firmware.cancel.send_replace(true);
}

/// The pilot has seen how the flash ended.
#[tauri::command]
pub fn firmware_flash_dismiss(firmware: State<'_, Firmware>) {
    firmware.status.send_if_modified(|status| {
        let over = !matches!(status, FlashStatus::Running { .. } | FlashStatus::Idle);
        if over {
            *status = FlashStatus::Idle;
        }
        over
    });
}

/// Streams the flash to the UI, starting with where it is now.
#[tauri::command]
pub fn subscribe_flash(firmware: State<'_, Firmware>, on_status: Channel<FlashStatus>) {
    let mut status = firmware.status.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let current = status.borrow_and_update().clone();
            if on_status.send(current).is_err() || status.changed().await.is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use gcs_types::{
        FirmwareChannel, FirmwareVehicle, LinkState, LinkStats, StreamProfile, SystemStatus,
        VehicleCalibration, VehicleClass, VehicleTelemetry,
    };

    use super::*;

    const BOARD: u32 = 1063;

    fn port(name: &str, hint: SerialPortHint) -> SerialPortInfo {
        SerialPortInfo {
            name: name.into(),
            usb_vid: Some(1),
            usb_pid: Some(1),
            manufacturer: None,
            product: None,
            serial_number: None,
            hint: Some(hint),
            suggested_baud: None,
        }
    }

    fn link(id: LinkId, config: LinkConfig) -> LinkInfo {
        LinkInfo {
            id,
            name: format!("link {id}"),
            config,
            stream_profile: StreamProfile::Normal,
            state: LinkState::Connected,
            error: None,
            retry_in_ms: None,
            stats: LinkStats {
                rx_bytes_per_s: 0.0,
                tx_bytes_per_s: 0.0,
                rx_frames: 0.0,
                tx_frames: 0.0,
                lost_frames: 0.0,
                crc_errors: 0.0,
                quality_pct: None,
                last_rx_age_ms: None,
                radio: None,
            },
            vehicle_sysids: Vec::new(),
        }
    }

    fn serial(id: LinkId, port: &str) -> LinkInfo {
        link(
            id,
            LinkConfig::Serial {
                port: port.into(),
                baud: 115_200,
            },
        )
    }

    fn vehicle(system_id: u8, link: LinkId, armed: bool) -> VehicleInfo {
        VehicleInfo {
            system_id,
            component_id: 1,
            class: VehicleClass::Copter,
            mav_type: 2,
            armed,
            custom_mode: 0,
            mode_name: None,
            system_status: Some(SystemStatus::Standby),
            heartbeat_age_ms: 0,
            stale: false,
            links: vec![link],
            firmware_version: None,
            board_id: Some(BOARD),
            unique_id: None,
            peripherals: Vec::new(),
            telemetry: VehicleTelemetry::default(),
            mission_transfer: None,
            param_transfer: None,
            log_transfer: None,
            file_transfer: None,
            param_revision: None,
            reboots: 0,
            starting: false,
            restart_unknown: false,
            calibration: VehicleCalibration::default(),
        }
    }

    fn snapshot(links: Vec<LinkInfo>, vehicles: Vec<VehicleInfo>) -> GcsSnapshot {
        GcsSnapshot {
            links,
            vehicles,
            ..GcsSnapshot::default()
        }
    }

    fn ports() -> Vec<SerialPortInfo> {
        vec![
            port("usb1", SerialPortHint::FlightController),
            port("usb2", SerialPortHint::FlightController),
            port("radio", SerialPortHint::TelemetryRadio),
        ]
    }

    #[test]
    fn restarts_the_vehicle_on_the_port_and_frees_the_other_usb_ports() {
        let udp = LinkConfig::UdpListen {
            bind_host: "0.0.0.0".into(),
            port: 14550,
        };
        let s = snapshot(
            vec![
                serial(1, "usb1"),
                serial(2, "usb2"),
                serial(3, "radio"),
                link(4, udp),
            ],
            vec![vehicle(1, 1, false), vehicle(2, 2, false), vehicle(3, 3, true)],
        );
        let pause = plan_pause(&s, &ports(), Some("usb1"), BOARD).unwrap();
        assert_eq!(
            pause,
            Pause {
                close: vec![2],
                reboot: Some((1, 1))
            }
        );
        // Waiting for a board: whichever is plugged in must find its port free.
        let pause = plan_pause(&s, &ports(), None, BOARD).unwrap();
        assert_eq!(
            pause,
            Pause {
                close: vec![1, 2],
                reboot: None
            }
        );
    }

    #[test]
    fn never_touches_an_armed_vehicle() {
        let s = snapshot(
            vec![serial(1, "usb1"), serial(2, "usb2")],
            vec![vehicle(1, 1, true), vehicle(2, 2, false)],
        );
        assert_eq!(
            plan_pause(&s, &ports(), Some("usb1"), BOARD),
            Err(FlashError::Armed)
        );
        let pause = plan_pause(&s, &ports(), Some("usb2"), BOARD).unwrap();
        assert_eq!(
            pause,
            Pause {
                close: Vec::new(),
                reboot: Some((2, 2))
            }
        );
    }

    #[test]
    fn does_not_restart_a_vehicle_for_another_boards_firmware() {
        let mut s = snapshot(vec![serial(1, "usb1")], vec![vehicle(1, 1, false)]);
        assert_eq!(
            plan_pause(&s, &ports(), Some("usb1"), 9),
            Err(FlashError::WrongBoard {
                board_id: BOARD,
                firmware_board_id: 9
            })
        );
        // Not known: the bootloader will say.
        s.vehicles[0].board_id = None;
        assert!(
            plan_pause(&s, &ports(), Some("usb1"), 9)
                .unwrap()
                .reboot
                .is_some()
        );
        // Silent: only its port is freed.
        s.vehicles[0].stale = true;
        let pause = plan_pause(&s, &ports(), Some("usb1"), 9).unwrap();
        assert_eq!(
            pause,
            Pause {
                close: vec![1],
                reboot: None
            }
        );
        // Silent, but last heard armed: hands off.
        s.vehicles[0].armed = true;
        assert_eq!(
            plan_pause(&s, &ports(), Some("usb1"), BOARD),
            Err(FlashError::Armed)
        );
        // Two vehicles behind one port: which one is the board?
        s.vehicles = vec![vehicle(1, 1, false), vehicle(2, 1, false)];
        assert_eq!(
            plan_pause(&s, &ports(), Some("usb1"), BOARD),
            Err(FlashError::SeveralBoards { count: 2 })
        );
    }

    fn release() -> FirmwareRelease {
        FirmwareRelease {
            path: "Copter/stable/X/arducopter.apj".into(),
            platform: "X".into(),
            board_id: BOARD,
            vehicle: FirmwareVehicle::Copter,
            channel: FirmwareChannel::Stable,
            version: "4.7.3".into(),
            git_sha: "d9c5097c".into(),
            image_bytes: 4,
        }
    }

    fn apj_file(board_id: u32) -> Vec<u8> {
        // zlib of [1, 2, 3, 4].
        format!(
            r#"{{"magic":"APJFWv1","board_id":{board_id},"image_size":4,"git_identity":"d9c5097c","image":"eJxjZGJmAQAAGAAL"}}"#
        )
        .into_bytes()
    }

    #[test]
    fn a_download_must_be_what_the_list_says() {
        let apj = Apj::parse(&apj_file(BOARD)).unwrap();
        assert_eq!(matches_release(&apj, &release()), Ok(()));
        let differs = |change: fn(&mut Apj)| {
            let mut apj = apj.clone();
            change(&mut apj);
            matches_release(&apj, &release())
        };
        let mismatch = |what| Err(FirmwareError::Mismatch { what });
        assert_eq!(differs(|a| a.board_id = 9), mismatch(FirmwareMismatch::BoardId));
        assert_eq!(differs(|a| a.image_bytes = 8), mismatch(FirmwareMismatch::Size));
        assert_eq!(
            differs(|a| a.git_sha = Some("00000000".into())),
            mismatch(FirmwareMismatch::Version)
        );
        assert_eq!(differs(|a| a.git_sha = None), mismatch(FirmwareMismatch::Version));
    }

    fn request(file_id: u32) -> FlashRequest {
        FlashRequest {
            file_id,
            port: None,
            dry_run: false,
        }
    }

    #[tokio::test]
    async fn flashes_only_the_file_that_was_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let firmware = Firmware::new(dir.path().into());
        assert_eq!(firmware.begin(&request(0)).unwrap_err(), FlashError::NoFirmware);
        let first = firmware
            .prepare("a.apj".into(), apj_file(BOARD), None)
            .await
            .unwrap();
        let second = firmware.prepare("b.apj".into(), apj_file(9), None).await.unwrap();
        assert_eq!(
            firmware.begin(&request(first.id)).unwrap_err(),
            FlashError::NoFirmware
        );
        assert!(!firmware.is_flashing());
        assert_eq!(firmware.begin(&request(second.id)).unwrap().board_id, 9);
        assert!(firmware.is_flashing());
        assert_eq!(firmware.begin(&request(second.id)).unwrap_err(), FlashError::Busy);
        assert_eq!(
            firmware.prepare("c.apj".into(), apj_file(BOARD), None).await,
            Err(FirmwareError::Flashing)
        );
    }

    #[test]
    fn two_updates_can_save_the_list_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CACHE_FILE);
        let saved = Saved {
            format: CACHE_FORMAT,
            fetched_unix_s: 5.0,
            etag: None,
            catalog: Catalog::default(),
        };
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| (0..50).for_each(|_| write_cache(&path, &saved).unwrap()));
            }
        });
        assert!(read_cache(&path).is_some());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn keeps_the_list_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let firmware = Firmware::new(dir.path().join("firmware"));
        assert!(firmware.saved().await.is_none());
        assert_eq!(firmware.download("x").await, Err(FirmwareError::NotListed));
        let mut saved = Saved {
            format: CACHE_FORMAT,
            fetched_unix_s: 5.0,
            etag: Some("\"e\"".into()),
            catalog: Catalog::default(),
        };
        let path = dir.path().join("firmware").join(CACHE_FILE);
        write_cache(&path, &saved).unwrap();
        assert_eq!(firmware.saved().await.unwrap().fetched_unix_s, 5.0);
        // Only what the list names is ever downloaded.
        assert_eq!(
            firmware.download("../secret").await,
            Err(FirmwareError::NotListed)
        );
        saved.format = CACHE_FORMAT + 1;
        write_cache(&path, &saved).unwrap();
        assert!(read_cache(&path).is_none());
        std::fs::write(&path, b"junk").unwrap();
        assert!(read_cache(&path).is_none());
    }
}
