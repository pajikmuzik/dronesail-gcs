//! Starts ArduPilot SITL simulators on this computer and connects to them.
//!
//! The SITL binary (`build/sitl/bin/arducopter`, …) opens SERIAL0 as a TCP
//! server on 5760 + 10 × instance and waits for a client before the autopilot
//! runs (`tcp:0:wait`, see `libraries/AP_HAL_SITL/SITL_State.h`). So the GCS
//! starts the process and opens a TCP link straight away; the link's own
//! reconnect backoff covers the moment before the port is listening.
//!
//! The command line mirrors what `Tools/autotest/sim_vehicle.py` runs, without
//! MAVProxy: `--model`, `--speedup`, `--instance`, `--home`, `--defaults` and
//! `-w` to wipe the simulated EEPROM. Each instance runs in its own folder in
//! the app data dir, where SITL keeps `eeprom.bin` (parameters) and its logs.
//!
//! A simulator belongs to its link: closing the link stops it, and when the
//! simulator exits by itself the link is closed. Quitting the app stops all.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gcs_types::{
    LinkConfig, LinkId, LinkRequest, SitlExit, SitlInstanceInfo, SitlStartRequest, SitlStatus, SitlVehicle,
    StreamProfile,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;

use crate::error::AppError;
use crate::gcs::Gcs;

/// SERIAL0's TCP port for instance 0.
pub const BASE_TCP_PORT: u16 = 5760;
/// SITL moves every port by this much per instance (`--instance`).
const PORT_STEP_PER_INSTANCE: u16 = 10;
/// Instances tried when looking for free ports.
const MAX_INSTANCES: u8 = 10;
/// Start location as lat,lon,alt MSL m,heading deg: ArduPilot's own default,
/// near Canberra (CMAC in its locations.txt; as in tools/sitl).
pub const DEFAULT_HOME: &str = "-35.363261,149.165230,584,353";
/// Simulation speed factor; 1 is real time.
const SPEEDUP: &str = "1";
/// How long to watch a new simulator for an immediate failure (bad defaults
/// file, missing library) before connecting to it.
const STARTUP_GRACE: Duration = Duration::from_millis(600);
/// How often running simulators are checked for having exited.
const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// Output lines kept to explain why a simulator stopped.
const TAIL_LINES: usize = 8;

/// How to run one vehicle type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VehicleSpec {
    /// Binary in `build/sitl/bin`.
    pub binary: &'static str,
    /// SITL physics model (`--model`).
    pub model: &'static str,
    /// Default parameter files, relative to the checkout; the first that
    /// exists is used. ArduPilot moved some of them between versions.
    pub defaults: &'static [&'static str],
    /// Name for the link and logs.
    pub label: &'static str,
}

/// Binary, model and defaults for each vehicle, as `Tools/autotest/pysim/vehicleinfo.json` has them.
pub fn spec(vehicle: SitlVehicle) -> VehicleSpec {
    match vehicle {
        SitlVehicle::Copter => VehicleSpec {
            binary: "arducopter",
            model: "quad",
            defaults: &["Tools/autotest/default_params/copter.parm"],
            label: "Copter",
        },
        SitlVehicle::Plane => VehicleSpec {
            binary: "arduplane",
            model: "plane",
            defaults: &[
                "Tools/autotest/models/plane.parm",
                "Tools/autotest/default_params/plane.parm",
            ],
            label: "Plane",
        },
        SitlVehicle::QuadPlane => VehicleSpec {
            binary: "arduplane",
            model: "quadplane",
            defaults: &["Tools/autotest/default_params/quadplane.parm"],
            label: "QuadPlane",
        },
        SitlVehicle::Rover => VehicleSpec {
            binary: "ardurover",
            model: "rover",
            defaults: &["Tools/autotest/default_params/rover.parm"],
            label: "Rover",
        },
    }
}

/// SERIAL0's TCP port for an instance.
pub fn tcp_port(instance: u8) -> u16 {
    BASE_TCP_PORT + PORT_STEP_PER_INSTANCE * u16::from(instance)
}

/// Path of a vehicle's SITL binary inside an ArduPilot checkout.
pub fn binary_path(dir: &Path, vehicle: SitlVehicle) -> PathBuf {
    dir.join("build/sitl/bin").join(format!(
        "{}{}",
        spec(vehicle).binary,
        std::env::consts::EXE_SUFFIX
    ))
}

/// Vehicles whose binary is built in `dir`.
pub fn available(dir: &Path) -> Vec<SitlVehicle> {
    SitlVehicle::ALL
        .into_iter()
        .filter(|v| binary_path(dir, *v).is_file())
        .collect()
}

/// First default parameter file that exists for the vehicle.
pub fn defaults_file(dir: &Path, vehicle: SitlVehicle) -> Option<PathBuf> {
    spec(vehicle)
        .defaults
        .iter()
        .map(|rel| dir.join(rel))
        .find(|path| path.is_file())
}

/// Folders to look in for an ArduPilot checkout. A folder set by the user is
/// the only candidate, so a wrong path shows up as "not found".
pub fn candidates(setting: Option<&str>, home: Option<&Path>) -> Vec<PathBuf> {
    if let Some(dir) = setting.map(str::trim).filter(|d| !d.is_empty()) {
        return vec![PathBuf::from(dir)];
    }
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("ARDUPILOT_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if cfg!(debug_assertions) {
        // Developer layout used by tools/sitl: ../ardupilot-src next to this repo.
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ardupilot-src"));
    }
    if let Some(home) = home {
        for rel in ["ardupilot", "ardupilot-src", "src/ardupilot"] {
            dirs.push(home.join(rel));
        }
    }
    dirs
}

/// The ArduPilot checkout to use for these settings.
pub fn locate<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    settings: &gcs_types::Settings,
) -> Option<PathBuf> {
    use tauri::Manager;
    let home = app.path().home_dir().ok();
    find_ardupilot_dir(&candidates(
        settings.sitl_ardupilot_dir.as_deref(),
        home.as_deref(),
    ))
}

/// The first candidate with at least one SITL binary built.
pub fn find_ardupilot_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|dir| !available(dir).is_empty())
        .map(|dir| dir.canonicalize().unwrap_or_else(|_| dir.clone()))
}

/// Command-line arguments for the SITL binary.
pub fn args(vehicle: SitlVehicle, instance: u8, defaults: Option<&Path>, wipe: bool) -> Vec<String> {
    let mut args = vec![
        "--model".to_owned(),
        spec(vehicle).model.to_owned(),
        "--speedup".to_owned(),
        SPEEDUP.to_owned(),
        "--instance".to_owned(),
        instance.to_string(),
        "--home".to_owned(),
        DEFAULT_HOME.to_owned(),
    ];
    if let Some(path) = defaults {
        args.push("--defaults".to_owned());
        args.push(path.display().to_string());
    }
    if wipe {
        args.push("-w".to_owned());
    }
    args
}

/// How long to wait when probing whether something listens on a local port.
const PORT_PROBE_TIMEOUT: Duration = Duration::from_millis(200);

/// True when nothing listens on the port and we could bind it.
fn port_is_free(port: u16) -> bool {
    let local = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    // A SITL started from a terminal may listen on any address; connecting
    // finds it whatever address it bound (and only unblocks its wait).
    if std::net::TcpStream::connect_timeout(&local, PORT_PROBE_TIMEOUT).is_ok() {
        return false;
    }
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// Lowest instance whose SERIAL0 port is not taken by us or anything else.
fn free_instance(taken: &[u8]) -> Option<u8> {
    (0..MAX_INSTANCES).find(|n| !taken.contains(n) && port_is_free(tcp_port(*n)))
}

/// Last lines a simulator printed.
type Tail = Arc<Mutex<VecDeque<String>>>;

struct Running {
    info: SitlInstanceInfo,
    child: Child,
    tail: Tail,
}

#[derive(Default)]
struct State {
    dir: Option<PathBuf>,
    /// Keyed by a run id, so a reused instance number never confuses a watcher.
    running: BTreeMap<u64, Running>,
    next_run: u64,
    last_exit: Option<SitlExit>,
}

/// The simulator launcher, managed as Tauri state.
pub struct Sitl {
    state: Arc<Mutex<State>>,
    status: watch::Sender<SitlStatus>,
    /// Serializes starts, so two clicks cannot pick the same instance.
    starting: tokio::sync::Mutex<()>,
    run_root: PathBuf,
}

impl std::fmt::Debug for Sitl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sitl")
            .field("run_root", &self.run_root)
            .finish_non_exhaustive()
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn status_of(state: &State) -> SitlStatus {
    SitlStatus {
        ardupilot_dir: state.dir.as_ref().map(|d| d.display().to_string()),
        available: state.dir.as_deref().map(available).unwrap_or_default(),
        running: state.running.values().map(|r| r.info.clone()).collect(),
        last_exit: state.last_exit.clone(),
    }
}

fn tail_text(tail: &Tail) -> String {
    let lines = tail.lock().unwrap_or_else(PoisonError::into_inner);
    lines.iter().cloned().collect::<Vec<_>>().join("\n")
}

/// Logs a simulator's output and keeps its last lines.
fn capture<R: AsyncRead + Unpin + Send + 'static>(reader: R, instance: u8, tail: Tail) {
    tauri::async_runtime::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            tracing::debug!(target: "sitl", instance, "{line}");
            let mut tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
            if tail.len() == TAIL_LINES {
                tail.pop_front();
            }
            tail.push_back(line);
        }
    });
}

impl Sitl {
    /// `run_root` holds one working folder per instance.
    pub fn new(run_root: PathBuf, dir: Option<PathBuf>) -> Self {
        let state = State {
            dir,
            ..State::default()
        };
        let (status, _) = watch::channel(status_of(&state));
        Self {
            state: Arc::new(Mutex::new(state)),
            status,
            starting: tokio::sync::Mutex::new(()),
            run_root,
        }
    }

    fn publish(&self) {
        self.status.send_replace(status_of(&lock(&self.state)));
    }

    /// Current status and every later change.
    pub fn subscribe(&self) -> watch::Receiver<SitlStatus> {
        self.status.subscribe()
    }

    /// Uses another ArduPilot checkout (after the setting changed).
    pub fn set_dir(&self, dir: Option<PathBuf>) {
        lock(&self.state).dir = dir;
        self.publish();
    }

    /// Starts a simulator and opens a link to it.
    pub async fn start(&self, gcs: &Gcs, request: SitlStartRequest) -> Result<SitlInstanceInfo, AppError> {
        let _one_at_a_time = self.starting.lock().await;
        let vehicle = request.vehicle;
        let spec = spec(vehicle);
        let (dir, taken) = {
            let state = lock(&self.state);
            let taken: Vec<u8> = state.running.values().map(|r| r.info.instance).collect();
            (state.dir.clone(), taken)
        };
        let dir = dir.ok_or_else(|| AppError::Sitl("no ArduPilot SITL build found".into()))?;
        let binary = binary_path(&dir, vehicle);
        if !binary.is_file() {
            return Err(AppError::Sitl(format!(
                "{} is not built in {} (run ./waf {})",
                spec.binary,
                dir.display(),
                spec.binary.trim_start_matches("ardu")
            )));
        }
        let instance = free_instance(&taken).ok_or_else(|| {
            AppError::Sitl(format!("no free SITL ports (instances 0–{})", MAX_INSTANCES - 1))
        })?;
        let port = tcp_port(instance);
        let work_dir = self
            .run_root
            .join(format!("{}-{instance}", spec.label.to_lowercase()));
        std::fs::create_dir_all(&work_dir)?;

        let defaults = defaults_file(&dir, vehicle);
        let args = args(vehicle, instance, defaults.as_deref(), request.wipe_params);
        tracing::info!(binary = %binary.display(), ?args, dir = %work_dir.display(), "starting SITL");
        let mut child = Command::new(&binary)
            .args(&args)
            .current_dir(&work_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|err| AppError::Sitl(format!("could not start {}: {err}", binary.display())))?;
        let tail: Tail = Arc::default();
        if let Some(out) = child.stdout.take() {
            capture(out, instance, tail.clone());
        }
        if let Some(err) = child.stderr.take() {
            capture(err, instance, tail.clone());
        }

        tokio::time::sleep(STARTUP_GRACE).await;
        if let Some(code) = child.try_wait()? {
            return Err(AppError::Sitl(format!(
                "SITL {} stopped at start ({code}):\n{}",
                spec.label,
                tail_text(&tail)
            )));
        }

        let link_request = LinkRequest {
            config: LinkConfig::Tcp {
                host: "127.0.0.1".into(),
                port,
            },
            stream_profile: StreamProfile::Normal,
            name: Some(format!("SITL {} #{instance}", spec.label)),
        };
        let link_id = gcs.0.open_link(link_request)?; // drops (kills) the child on error
        let info = SitlInstanceInfo {
            instance,
            vehicle,
            tcp_port: port,
            link_id: Some(link_id),
        };
        let run = {
            let mut state = lock(&self.state);
            let run = state.next_run;
            state.next_run += 1;
            state.running.insert(
                run,
                Running {
                    info: info.clone(),
                    child,
                    tail,
                },
            );
            run
        };
        self.publish();
        self.watch(run, gcs.clone());
        Ok(info)
    }

    /// Notices when a simulator exits by itself, then closes its link.
    fn watch(&self, run: u64, gcs: Gcs) {
        let state = self.state.clone();
        let status = self.status.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(POLL_INTERVAL).await;
                let mut guard = lock(&state);
                let Some(running) = guard.running.get_mut(&run) else {
                    return; // stopped by the user
                };
                let code = match running.child.try_wait() {
                    Ok(None) => continue,
                    Ok(Some(code)) => code.to_string(),
                    Err(err) => err.to_string(),
                };
                let Some(running) = guard.running.remove(&run) else {
                    return;
                };
                let label = spec(running.info.vehicle).label;
                let tail = tail_text(&running.tail);
                tracing::warn!(instance = running.info.instance, %code, %tail, "SITL stopped by itself");
                let seq = guard.last_exit.as_ref().map_or(0, |e| e.seq.wrapping_add(1));
                guard.last_exit = Some(SitlExit {
                    seq,
                    message: format!("SITL {label} #{} stopped ({code}).", running.info.instance),
                });
                status.send_replace(status_of(&guard));
                drop(guard);
                if let Some(link) = running.info.link_id
                    && let Err(err) = gcs.0.close(link)
                {
                    tracing::warn!(%err, "could not close the SITL link");
                }
                return;
            }
        });
    }

    /// Stops the simulator connected to `link`, if the GCS started one.
    pub fn stop_for_link(&self, link: LinkId) {
        let stopped = {
            let mut state = lock(&self.state);
            let run = state
                .running
                .iter()
                .find(|(_, r)| r.info.link_id == Some(link))
                .map(|(run, _)| *run);
            run.and_then(|run| state.running.remove(&run))
        };
        if let Some(mut running) = stopped {
            tracing::info!(instance = running.info.instance, "stopping SITL");
            if let Err(err) = running.child.start_kill() {
                tracing::warn!(%err, "could not stop SITL");
            }
            self.publish();
        }
    }

    /// Stops every simulator (the app is quitting).
    pub fn stop_all(&self) {
        let mut state = lock(&self.state);
        for (_, mut running) in std::mem::take(&mut state.running) {
            if let Err(err) = running.child.start_kill() {
                tracing::warn!(%err, "could not stop SITL");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_checkout(binaries: &[&str], defaults: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in binaries {
            let path = dir
                .path()
                .join("build/sitl/bin")
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            std::fs::create_dir_all(path.parent().expect("parent")).expect("bin dir");
            std::fs::write(path, b"").expect("binary");
        }
        for rel in defaults {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("params dir");
            std::fs::write(path, b"").expect("defaults");
        }
        dir
    }

    #[test]
    fn ports_move_by_ten_per_instance() {
        assert_eq!(tcp_port(0), 5760);
        assert_eq!(tcp_port(1), 5770);
        assert_eq!(tcp_port(9), 5850);
    }

    #[test]
    fn plane_binary_serves_plane_and_quadplane() {
        let dir = fake_checkout(&["arduplane"], &[]);
        assert_eq!(
            available(dir.path()),
            vec![SitlVehicle::Plane, SitlVehicle::QuadPlane]
        );
    }

    #[test]
    fn a_checkout_needs_a_built_binary() {
        let empty = fake_checkout(&[], &[]);
        let built = fake_checkout(&["arducopter"], &[]);
        let found = find_ardupilot_dir(&[empty.path().to_path_buf(), built.path().to_path_buf()]);
        assert_eq!(found, Some(built.path().canonicalize().expect("canonical")));
        assert_eq!(find_ardupilot_dir(&[empty.path().to_path_buf()]), None);
    }

    #[test]
    fn a_folder_set_by_the_user_is_the_only_candidate() {
        assert_eq!(
            candidates(Some(" /opt/ap "), None),
            vec![PathBuf::from("/opt/ap")]
        );
        let home = Path::new("/home/pilot");
        let found = candidates(Some("  "), Some(home));
        assert!(
            found.contains(&home.join("ardupilot")),
            "blank setting searches the usual places"
        );
    }

    #[test]
    fn newer_plane_defaults_win_and_older_ones_still_work() {
        let both = fake_checkout(
            &["arduplane"],
            &[
                "Tools/autotest/models/plane.parm",
                "Tools/autotest/default_params/plane.parm",
            ],
        );
        let found = defaults_file(both.path(), SitlVehicle::Plane).expect("defaults");
        assert!(found.ends_with("models/plane.parm"));
        let old = fake_checkout(&["arduplane"], &["Tools/autotest/default_params/plane.parm"]);
        let found = defaults_file(old.path(), SitlVehicle::Plane).expect("defaults");
        assert!(found.ends_with("default_params/plane.parm"));
        assert_eq!(defaults_file(old.path(), SitlVehicle::Rover), None);
    }

    #[test]
    fn command_line_matches_sim_vehicle() {
        let args = args(
            SitlVehicle::QuadPlane,
            2,
            Some(Path::new("/ap/quadplane.parm")),
            true,
        );
        assert_eq!(
            args,
            [
                "--model",
                "quadplane",
                "--speedup",
                "1",
                "--instance",
                "2",
                "--home",
                DEFAULT_HOME,
                "--defaults",
                "/ap/quadplane.parm",
                "-w"
            ]
        );
        let args = args_without_defaults();
        assert!(!args.contains(&"--defaults".to_owned()) && !args.contains(&"-w".to_owned()));
    }

    fn args_without_defaults() -> Vec<String> {
        args(SitlVehicle::Copter, 0, None, false)
    }

    /// Starts a real SITL of every built vehicle from the local ArduPilot
    /// checkout, waits until the GCS classifies it, then disconnects and
    /// checks the simulator stopped. Needs a SITL build (`$ARDUPILOT_DIR` or
    /// the usual places):
    /// `cargo test -p dronesail-gcs sitl_start_and_stop -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a local ArduPilot SITL build"]
    async fn sitl_start_and_stop() {
        use gcs_types::VehicleClass;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let dir = find_ardupilot_dir(&candidates(None, home.as_deref())).expect("an ArduPilot SITL build");
        let run_root = tempfile::tempdir().expect("run dir");
        let sitl = Sitl::new(run_root.path().to_path_buf(), Some(dir.clone()));
        let gcs = Gcs(gcs_core::GcsHandle::spawn(gcs_core::DriverConfig {
            core: gcs_core::CoreConfig::default(),
            tlog_dir: None,
        }));

        for vehicle in available(&dir) {
            let expected = match vehicle {
                SitlVehicle::Copter => VehicleClass::Copter,
                SitlVehicle::Plane => VehicleClass::Plane,
                SitlVehicle::QuadPlane => VehicleClass::QuadPlane,
                SitlVehicle::Rover => VehicleClass::Rover,
            };
            let info = sitl
                .start(
                    &gcs,
                    SitlStartRequest {
                        vehicle,
                        wipe_params: true,
                    },
                )
                .await
                .expect("SITL starts");
            let link = info.link_id.expect("a link");

            let mut snapshots = gcs.0.subscribe();
            let mode = tokio::time::timeout(Duration::from_secs(30), async {
                loop {
                    let found = snapshots
                        .borrow_and_update()
                        .vehicles
                        .iter()
                        .find(|v| v.class == expected && !v.stale)
                        .map(|v| v.mode_name.clone());
                    if let Some(mode) = found {
                        return mode;
                    }
                    snapshots.changed().await.expect("core running");
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{vehicle:?} not classified within 30 s"));
            println!(
                "{vehicle:?}: instance {} on TCP {}, mode {mode:?}",
                info.instance, info.tcp_port
            );
            assert_eq!(sitl.subscribe().borrow().running.len(), 1);

            gcs.0.close(link).expect("close link");
            sitl.stop_for_link(link);
            assert!(sitl.subscribe().borrow().running.is_empty());
            let freed = tokio::time::timeout(Duration::from_secs(5), async {
                while !port_is_free(info.tcp_port) {
                    tokio::time::sleep(POLL_INTERVAL).await;
                }
            })
            .await;
            assert!(freed.is_ok(), "TCP {} still in use after stopping", info.tcp_port);
            // Let the core drop the vehicle before the next one reuses sysid 1.
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    }
}
