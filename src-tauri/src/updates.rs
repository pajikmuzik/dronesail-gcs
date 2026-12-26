//! Updates of the app from its GitHub releases (ADR 0035).
//!
//! Every release has a small file, `latest.json`, with its version and, for
//! each system, the address and signature of the file to install. The app
//! downloads both itself: over HTTPS, from GitHub only, never more than a
//! limit. The updater plugin compares the version, checks the signature and
//! replaces the app. The web view can only ask for the steps below; the
//! plugin's own commands are not allowed to it.
//!
//! Updating closes the app, so [`Updates::blocker`] is asked before the
//! download, before the install and before the restart.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gcs_types::{
    FlashStatus, GcsSnapshot, MapDownload, OfflineMaps, UpdateBlocker, UpdateError, UpdateState,
    UpdateStatus, UpdateWay,
};
use reqwest::Url;
use reqwest::redirect::{Attempt, Policy};
use tauri::ipc::Channel;
use tauri::utils::config::BundleType;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Config, RemoteRelease, Update, UpdaterExt};
use tokio::sync::watch;

use crate::download::{self, DownloadError};
use crate::error::AppError;
use crate::sitl::Sitl;

/// What is new in the newest version, and its files.
const RELEASE_PAGE: &str = "https://github.com/pajikmuzik/dronesail-gcs/releases/latest";
/// GitHub sends the browser from a release to a server under this name.
const GITHUB_FILES: &str = ".githubusercontent.com";
const MAX_REDIRECTS: usize = 5;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The app's own start comes first.
const START_DELAY: Duration = Duration::from_secs(5);

const MAX_MANIFEST_BYTES: u32 = 256 * 1024;
/// The largest file so far, the AppImage, has about 100 MB.
const MAX_FILE_BYTES: u32 = 400 * 1024 * 1024;
/// The page doesn't need to hear of every network packet.
const PROGRESS_STEP_BYTES: u64 = 512 * 1024;

struct Inner {
    config: Config,
    client: Result<reqwest::Client, String>,
    way: UpdateWay,
    status: watch::Sender<UpdateStatus>,
    cancel: watch::Sender<bool>,
    /// The version the last check found, to be installed by the app itself.
    found: Mutex<Option<Update>>,
    /// The downloaded file. It stays in memory, where no other program can
    /// change it before it is installed.
    file: Mutex<Option<Vec<u8>>>,
    gcs: watch::Receiver<GcsSnapshot>,
    flash: watch::Receiver<FlashStatus>,
    maps: watch::Receiver<OfflineMaps>,
    /// Open the new version when this one has ended (macOS).
    open_again: AtomicBool,
}

#[derive(Clone)]
pub struct Updates(Arc<Inner>);

/// Why a step ended early.
enum Stop {
    Cancelled,
    Failed(UpdateError),
}

impl From<DownloadError> for Stop {
    fn from(error: DownloadError) -> Self {
        Self::Failed(match error {
            DownloadError::NotPublished => UpdateError::NotPublished,
            DownloadError::TooLarge { .. } => UpdateError::TooLarge,
            DownloadError::Network { message } => UpdateError::Network { message },
        })
    }
}

fn network(message: impl std::fmt::Display) -> UpdateError {
    UpdateError::Network {
        message: message.to_string(),
    }
}

fn update_error(error: tauri_plugin_updater::Error) -> UpdateError {
    use tauri_plugin_updater::Error;
    match error {
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => UpdateError::NoPackage,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => UpdateError::Signature,
        other => UpdateError::Install {
            message: other.to_string(),
        },
    }
}

/// Whether the app may load something from this address.
fn allowed(url: &Url, home: Option<&str>) -> bool {
    url.host_str()
        .is_some_and(|host| Some(host) == home || host.ends_with(GITHUB_FILES))
}

fn client(config: &Config) -> reqwest::Result<reqwest::Client> {
    let home = home(config).map(str::to_owned);
    let redirects = Policy::custom(move |attempt: Attempt| {
        if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error("too many redirects")
        } else if allowed(attempt.url(), home.as_deref()) {
            attempt.follow()
        } else {
            attempt.error("redirected to an unknown server")
        }
    });
    reqwest::Client::builder()
        .user_agent(crate::identity::USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // Only a test build with a server on the same computer sets this.
        .https_only(!config.dangerous_insecure_transport_protocol)
        .redirect(redirects)
        .build()
}

fn home(config: &Config) -> Option<&str> {
    config.endpoints.first().and_then(Url::host_str)
}

/// What the way of updating depends on.
struct Build<'a> {
    /// `tauri dev`.
    dev: bool,
    has_key: bool,
    bundle: Option<BundleType>,
    exe: &'a Path,
    /// The AppImage's own file, from its environment.
    appimage: bool,
}

fn way(build: &Build) -> UpdateWay {
    if build.dev || !build.has_key {
        return UpdateWay::Page;
    }
    match build.bundle {
        Some(BundleType::App) => {
            // The disk image, or the read-only copy macOS starts an app from
            // that was opened where it was downloaded ("translocation").
            let read_only = build.exe.starts_with("/Volumes")
                || build
                    .exe
                    .components()
                    .any(|part| part.as_os_str() == "AppTranslocation");
            if read_only {
                UpdateWay::MoveApp
            } else {
                UpdateWay::InApp
            }
        }
        Some(BundleType::Nsis) => UpdateWay::InApp,
        Some(BundleType::AppImage) if build.appimage => UpdateWay::InApp,
        // The plugin would install a `.deb` as administrator and ask for the
        // password in a window of its own.
        _ => UpdateWay::Page,
    }
}

/// What closing the app would cut off.
fn blocker(gcs: &GcsSnapshot, flash: &FlashStatus, maps: &OfflineMaps) -> Option<UpdateBlocker> {
    if matches!(flash, FlashStatus::Running { .. }) {
        return Some(UpdateBlocker::Flashing);
    }
    gcs.update_blocker.or_else(|| {
        matches!(maps.download, MapDownload::Running { .. }).then_some(UpdateBlocker::MapDownload)
    })
}

/// The body of an answer, with its progress, until `cancel` says stop.
async fn fetch(
    client: &reqwest::Client,
    url: Url,
    max: u32,
    mut cancel: watch::Receiver<bool>,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, Stop> {
    let load = async {
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|err| Stop::Failed(network(err)))?;
        Ok(download::body_with(response, max, progress).await?)
    };
    tokio::select! {
        body = load => body,
        _ = cancel.wait_for(|&stop| stop) => Err(Stop::Cancelled),
    }
}

impl Updates {
    pub fn new(
        app: &AppHandle,
        gcs: watch::Receiver<GcsSnapshot>,
        flash: watch::Receiver<FlashStatus>,
        maps: watch::Receiver<OfflineMaps>,
    ) -> Self {
        let config: Config = app
            .config()
            .plugins
            .0
            .get("updater")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default();
        let client = client(&config);
        if let Err(err) = &client {
            tracing::error!(%err, "update HTTP client setup failed");
        }
        let exe = tauri::utils::platform::current_exe().unwrap_or_default();
        let way = way(&Build {
            dev: tauri::is_dev(),
            has_key: !config.pubkey.is_empty(),
            bundle: tauri::utils::platform::bundle_type(),
            exe: &exe,
            appimage: std::env::var_os("APPIMAGE").is_some(),
        });
        tracing::info!(?way, "updates");
        Self(Arc::new(Inner {
            config,
            client: client.map_err(|err| err.to_string()),
            way,
            status: watch::channel(UpdateStatus::Idle).0,
            cancel: watch::channel(false).0,
            found: Mutex::default(),
            file: Mutex::default(),
            gcs,
            flash,
            maps,
            open_again: AtomicBool::new(false),
        }))
    }

    /// Looks for a new version soon after the start. A failure is only
    /// logged by [`Self::check`]; the page shows it to whoever opens it.
    pub fn check_after_start(&self, app: &AppHandle) {
        let (updates, app) = (self.clone(), app.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(START_DELAY).await;
            updates.check(&app).await;
        });
    }

    fn blocker(&self) -> Option<UpdateBlocker> {
        blocker(
            &self.0.gcs.borrow(),
            &self.0.flash.borrow(),
            &self.0.maps.borrow(),
        )
    }

    fn state(&self) -> UpdateState {
        UpdateState {
            status: self.0.status.borrow().clone(),
            blocker: self.blocker(),
            way: self.0.way,
        }
    }

    /// Whether the app's files are being replaced.
    pub fn is_installing(&self) -> bool {
        matches!(*self.0.status.borrow(), UpdateStatus::Installing { .. })
    }

    /// Goes to the next state only from the right one, so that two presses
    /// never start two of the same.
    fn step(&self, next: impl FnOnce(&UpdateStatus) -> Option<UpdateStatus>) -> bool {
        self.0.status.send_if_modified(|status| match next(status) {
            Some(new) => {
                *status = new;
                true
            }
            None => false,
        })
    }

    fn set(&self, status: UpdateStatus) {
        if let UpdateStatus::Failed { error } = &status {
            tracing::warn!(?error, "update failed");
        }
        self.0.status.send_replace(status);
    }

    async fn check(&self, app: &AppHandle) {
        let started = self.step(|status| {
            use UpdateStatus::*;
            matches!(status, Idle | UpToDate | Available { .. } | Failed { .. }).then_some(Checking)
        });
        if !started {
            return;
        }
        let status = match self.look(app).await {
            Ok(Some(version)) => {
                tracing::info!(version, "a new version is available");
                UpdateStatus::Available { version }
            }
            Ok(None) => UpdateStatus::UpToDate,
            Err(error) => UpdateStatus::Failed { error },
        };
        self.set(status);
    }

    /// The version to update to, if there is a newer one.
    async fn look(&self, app: &AppHandle) -> Result<Option<String>, UpdateError> {
        let client = self.0.client.as_ref().map_err(network)?;
        let url = self.0.config.endpoints.first().ok_or(UpdateError::NotPublished)?;
        let body = download::get(client, url.as_str(), MAX_MANIFEST_BYTES)
            .await
            .map_err(|err| match Stop::from(err) {
                Stop::Failed(error) => error,
                Stop::Cancelled => network("cancelled"),
            })?;
        let json: serde_json::Value = serde_json::from_slice(&body).map_err(network)?;
        let release: RemoteRelease = serde_json::from_value(json.clone()).map_err(network)?;
        if release.version <= app.package_info().version {
            return Ok(None);
        }
        let version = release.version.to_string();
        if self.0.way == UpdateWay::InApp {
            let found = self.updater(app)?.restore_update(json).map_err(update_error)?;
            *self.0.found.lock().unwrap_or_else(PoisonError::into_inner) = found;
        }
        Ok(Some(version))
    }

    fn updater(&self, app: &AppHandle) -> Result<tauri_plugin_updater::Updater, UpdateError> {
        let handle = app.clone();
        app.updater_builder()
            // Windows only: there the plugin starts the setup and ends the
            // app at once, without `RunEvent::Exit`.
            .on_before_exit(move || {
                handle.state::<Sitl>().stop_all();
                handle.cleanup_before_exit();
            })
            .build()
            .map_err(update_error)
    }

    fn found(&self) -> Option<Update> {
        self.0
            .found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn download(&self) {
        let Some(update) = self.found() else { return };
        if let Some(blocker) = self.blocker() {
            tracing::info!(?blocker, "no update now");
            return;
        }
        let version = update.version.clone();
        let progress = |done: u64, total: Option<u64>| UpdateStatus::Downloading {
            version: version.clone(),
            done_bytes: done as f64,
            total_bytes: total.map(|n| n as f64),
        };
        self.0.cancel.send_replace(false);
        if !self.step(|status| matches!(status, UpdateStatus::Available { .. }).then(|| progress(0, None))) {
            return;
        }
        let mut told = 0;
        let result = self
            .load(&update, |done, total| {
                if done >= told + PROGRESS_STEP_BYTES {
                    told = done;
                    self.0.status.send_replace(progress(done, total));
                }
            })
            .await;
        match result {
            Ok(file) => {
                tracing::info!(version, bytes = file.len(), "update downloaded, signature right");
                *self.0.file.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
                self.set(UpdateStatus::Ready { version });
            }
            Err(Stop::Cancelled) => self.set(UpdateStatus::Available { version }),
            Err(Stop::Failed(error)) => self.set(UpdateStatus::Failed { error }),
        }
    }

    /// The file of an update, once its signature is right.
    async fn load(&self, update: &Update, progress: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>, Stop> {
        let client = self.0.client.as_ref().map_err(|err| Stop::Failed(network(err)))?;
        let url = update.download_url.clone();
        if !allowed(&url, home(&self.0.config)) {
            return Err(Stop::Failed(network("the file is on an unknown server")));
        }
        let file = fetch(client, url, MAX_FILE_BYTES, self.0.cancel.subscribe(), progress).await?;
        let update = update.clone();
        tauri::async_runtime::spawn_blocking(move || update.verify(&file).map(|()| file))
            .await
            .map_err(|err| Stop::Failed(network(err)))?
            .map_err(|err| Stop::Failed(update_error(err)))
    }

    /// Replaces the app and starts it again. On Windows the plugin ends the
    /// app in the middle of this, and the setup starts the new one.
    async fn install(&self, app: &AppHandle) {
        let Some(update) = self.found() else { return };
        let version = update.version.clone();
        let installing = UpdateStatus::Installing {
            version: version.clone(),
        };
        if !self.step(|status| matches!(status, UpdateStatus::Ready { .. }).then_some(installing)) {
            return;
        }
        // Asked only now: from here on no flash can start.
        if let Some(blocker) = self.blocker() {
            tracing::info!(?blocker, "not installed now");
            self.set(UpdateStatus::Ready { version });
            return;
        }
        let Some(file) = self.0.file.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            self.set(UpdateStatus::Available { version });
            return;
        };
        tracing::info!(version, "installing the update");
        // Checks the signature once more.
        let installed = tauri::async_runtime::spawn_blocking(move || update.install(file)).await;
        let error = match installed {
            Ok(Ok(())) => None,
            Ok(Err(err)) => Some(update_error(err)),
            Err(err) => Some(UpdateError::Install {
                message: err.to_string(),
            }),
        };
        if let Some(error) = error {
            self.set(UpdateStatus::Failed { error });
            return;
        }
        self.set(UpdateStatus::Installed { version });
        self.restart(app);
    }

    /// Starts the new version, unless a vehicle became busy meanwhile.
    fn restart(&self, app: &AppHandle) {
        if !matches!(*self.0.status.borrow(), UpdateStatus::Installed { .. }) {
            return;
        }
        if let Some(blocker) = self.blocker() {
            tracing::info!(?blocker, "installed, but not started again now");
            return;
        }
        tracing::info!("starting again after the update");
        if cfg!(target_os = "macos") {
            self.0.open_again.store(true, Ordering::Relaxed);
            app.exit(0);
        } else {
            app.request_restart();
        }
    }

    /// Opens the new version as the last step of this one. macOS puts an app
    /// that was started by another one behind all windows, where its page
    /// sleeps; one that `open` starts comes to the front.
    pub fn open_again(&self) {
        if !self.0.open_again.load(Ordering::Relaxed) {
            return;
        }
        let exe = tauri::utils::platform::current_exe().unwrap_or_default();
        let Some(bundle) = exe.ancestors().nth(3) else {
            return;
        };
        let opened = std::process::Command::new("/usr/bin/open")
            .arg("-n")
            .arg(bundle)
            .status();
        if !matches!(opened, Ok(status) if status.success()) {
            tracing::error!(?opened, "the new version could not be opened");
        }
    }
}

/// Whether the app must stay open: its files are being replaced.
pub fn keeps_app_open(app: &AppHandle) -> bool {
    app.try_state::<Updates>()
        .is_some_and(|updates| updates.is_installing())
}

/// Asks GitHub for the newest version.
#[tauri::command]
pub async fn update_check(app: AppHandle, updates: State<'_, Updates>) -> Result<(), AppError> {
    updates.check(&app).await;
    Ok(())
}

/// Downloads the version the last check found. How it goes comes through
/// [`subscribe_updates`].
#[tauri::command]
pub async fn update_download(updates: State<'_, Updates>) -> Result<(), AppError> {
    updates.download().await;
    Ok(())
}

#[tauri::command]
pub fn update_cancel(updates: State<'_, Updates>) {
    updates.0.cancel.send_replace(true);
}

/// Installs the downloaded version and starts the app again. The UI has
/// asked the user.
#[tauri::command]
pub async fn update_install(app: AppHandle, updates: State<'_, Updates>) -> Result<(), AppError> {
    updates.install(&app).await;
    Ok(())
}

/// Starts the app again after an update that is already in place.
#[tauri::command]
pub fn update_restart(app: AppHandle, updates: State<'_, Updates>) {
    updates.restart(&app);
}

/// Opens the page of the newest version in the user's browser.
#[tauri::command]
pub async fn open_release_page(app: AppHandle) -> Result<(), AppError> {
    app.opener()
        .open_url(RELEASE_PAGE, None::<&str>)
        .map_err(|err| AppError::Io(err.to_string()))
}

/// Streams the state of updates to the UI, starting with the present one.
#[tauri::command]
pub fn subscribe_updates(updates: State<'_, Updates>, on_state: Channel<UpdateState>) {
    let updates = updates.inner().clone();
    tauri::async_runtime::spawn(async move {
        let mut status = updates.0.status.subscribe();
        let mut gcs = updates.0.gcs.clone();
        let mut flash = updates.0.flash.clone();
        let mut maps = updates.0.maps.clone();
        let mut last = None;
        loop {
            status.mark_unchanged();
            gcs.mark_unchanged();
            flash.mark_unchanged();
            maps.mark_unchanged();
            let state = updates.state();
            // The core publishes four times a second; the page needs only what is new.
            if last.as_ref() != Some(&state) {
                if on_state.send(state.clone()).is_err() {
                    return;
                }
                last = Some(state);
            }
            let changed = tokio::select! {
                changed = status.changed() => changed,
                changed = gcs.changed() => changed,
                changed = flash.changed() => changed,
                changed = maps.changed() => changed,
            };
            if changed.is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use gcs_types::FlashStage;

    use super::*;

    const MAC: &str = "/Applications/DroneSail GCS.app/Contents/MacOS/dronesail-gcs";

    fn build(bundle: Option<BundleType>, exe: &str) -> Build<'_> {
        Build {
            dev: false,
            has_key: true,
            bundle,
            exe: Path::new(exe),
            appimage: false,
        }
    }

    #[test]
    fn only_installed_apps_replace_themselves() {
        use UpdateWay::*;
        assert_eq!(way(&build(Some(BundleType::App), MAC)), InApp);
        assert_eq!(way(&build(Some(BundleType::Nsis), "app.exe")), InApp);
        // Its package manager owns the files of a `.deb`.
        assert_eq!(way(&build(Some(BundleType::Deb), "/usr/bin/app")), Page);
        assert_eq!(way(&build(Some(BundleType::Rpm), "/usr/bin/app")), Page);
        assert_eq!(way(&build(None, "/home/me/target/release/app")), Page);
        let mut image = build(Some(BundleType::AppImage), "/tmp/.mount/app");
        assert_eq!(way(&image), Page, "unpacked: there is no file to replace");
        image.appimage = true;
        assert_eq!(way(&image), InApp);
    }

    #[test]
    fn a_mac_app_must_be_moved_out_of_the_disk_image_first() {
        for exe in [
            "/Volumes/DroneSail GCS/DroneSail GCS.app/Contents/MacOS/dronesail-gcs",
            "/private/var/folders/x/T/AppTranslocation/1/d/DroneSail GCS.app/Contents/MacOS/dronesail-gcs",
        ] {
            assert_eq!(
                way(&build(Some(BundleType::App), exe)),
                UpdateWay::MoveApp,
                "{exe}"
            );
        }
    }

    #[test]
    fn without_a_key_nothing_is_installed() {
        let mac = || build(Some(BundleType::App), MAC);
        assert_eq!(
            way(&Build {
                has_key: false,
                ..mac()
            }),
            UpdateWay::Page
        );
        assert_eq!(way(&Build { dev: true, ..mac() }), UpdateWay::Page);
    }

    #[test]
    fn loads_from_github_only() {
        let ok = |url: &str| allowed(&Url::parse(url).unwrap(), Some("github.com"));
        assert!(ok(
            "https://github.com/pajikmuzik/dronesail-gcs/releases/download/v1/a"
        ));
        assert!(ok("https://release-assets.githubusercontent.com/a"));
        for other in [
            "https://example.com/a",
            "https://github.com.example.com/a",
            "https://evilgithubusercontent.com/a",
            "https://githubusercontent.com.example.com/a",
        ] {
            assert!(!ok(other), "{other}");
        }
    }

    fn maps(download: MapDownload) -> OfflineMaps {
        OfflineMaps {
            areas: Vec::new(),
            revision: 0,
            download,
        }
    }

    #[test]
    fn waits_for_flashes_vehicles_and_map_downloads() {
        let running = |replug| FlashStatus::Running {
            dry_run: true,
            stage: FlashStage::WaitingForBoard,
            percent: None,
            replug,
            board: None,
            can_cancel: true,
        };
        let map = MapDownload::Running {
            name: "a".into(),
            done_bytes: 0.0,
            total_bytes: None,
        };
        let idle = GcsSnapshot::default();
        let armed = GcsSnapshot {
            update_blocker: Some(UpdateBlocker::Armed),
            ..GcsSnapshot::default()
        };
        let none = maps(MapDownload::Idle);
        assert_eq!(blocker(&idle, &FlashStatus::Idle, &none), None);
        assert_eq!(
            blocker(&armed, &FlashStatus::Idle, &maps(map.clone())),
            Some(UpdateBlocker::Armed)
        );
        for replug in [true, false] {
            assert_eq!(
                blocker(&idle, &running(replug), &none),
                Some(UpdateBlocker::Flashing)
            );
        }
        assert_eq!(
            blocker(&idle, &FlashStatus::Idle, &maps(map)),
            Some(UpdateBlocker::MapDownload)
        );
        let over = maps(MapDownload::Done { name: "a".into() });
        assert_eq!(blocker(&idle, &FlashStatus::Cancelled, &over), None);
    }

    /// Answers one request.
    fn serve(answer: &'static str) -> Url {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            stream.write_all(answer.as_bytes()).unwrap();
            // Without the rest of the body, the download goes on.
            std::thread::sleep(Duration::from_secs(5));
        });
        Url::parse(&url).unwrap()
    }

    fn local() -> Config {
        Config {
            dangerous_insecure_transport_protocol: true,
            endpoints: vec![Url::parse("http://127.0.0.1/latest.json").unwrap()],
            ..Config::default()
        }
    }

    async fn load(answer: &'static str, max: u32, cancel: bool) -> Result<Vec<u8>, Stop> {
        let stop = watch::channel(cancel).0;
        fetch(
            &client(&local()).unwrap(),
            serve(answer),
            max,
            stop.subscribe(),
            |_, _| {},
        )
        .await
    }

    #[tokio::test]
    async fn a_download_has_a_limit_and_can_be_stopped() {
        const FILE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nfile";
        assert_eq!(load(FILE, 4, false).await.ok().unwrap(), b"file");
        assert!(matches!(
            load(FILE, 3, false).await,
            Err(Stop::Failed(UpdateError::TooLarge))
        ));
        let endless = "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nfile";
        assert!(matches!(load(endless, 9, true).await, Err(Stop::Cancelled)));
        let missing = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
        assert!(matches!(
            load(missing, 9, false).await,
            Err(Stop::Failed(UpdateError::NotPublished))
        ));
    }

    #[tokio::test]
    async fn follows_no_redirect_to_another_server() {
        let away = "HTTP/1.1 302 Found\r\nLocation: http://example.com/a\r\nContent-Length: 0\r\n\r\n";
        assert!(matches!(
            load(away, 9, false).await,
            Err(Stop::Failed(UpdateError::Network { .. }))
        ));
    }

    #[tokio::test]
    async fn the_released_app_uses_https_only() {
        let released = Config {
            dangerous_insecure_transport_protocol: false,
            ..local()
        };
        let request = client(&released).unwrap().get(serve("")).send().await;
        assert!(request.is_err_and(|err| err.is_builder()));
    }
}
