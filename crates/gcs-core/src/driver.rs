//! Runs [`Core`] on tokio: one task per open transport, one main loop that
//! owns the core, and a `watch` channel that publishes [`GcsSnapshot`]s.
//!
//! The main loop is the only place where state changes. Link tasks only move
//! bytes: they report what they received and send what they are given.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gcs_proto::frame::{FrameSplitter, RawFrame};
use gcs_proto::tlog::TlogWriter;
use gcs_proto::transport::{RECV_BUFFER_LEN, Transport};
use gcs_types::{
    ActionResult, AttitudeSample, FileChange, FileChangeResult, FileDownloadResult, FileError,
    FileListResult, GcsSnapshot, InspectorSnapshot, LinkConfig, LinkId, LinkRequest, LogDownloadResult,
    LogError, LogListResult, MessageKey, MissionResult, OsdMenuOp, OsdMenuResult, OutputConfig, ParamResult,
    ParamSetResult, StatusMessage, StreamGroup, TlogInfo, VehicleAction, VehicleLog,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tokio::time::{Instant, MissedTickBehavior, interval};

use crate::core::{Action, Core, CoreConfig, Input};
use crate::file_sink::FileSink;
use crate::file_transfer::{FileOp, FileOutcome};
use crate::log_transfer::{LogOp, LogOutcome};
use crate::missions::MissionOp;
use crate::params::ParamOp;
use crate::throttle::Throttle;

/// Timers, link loss and retries are checked this often.
const TICK_PERIOD: Duration = Duration::from_millis(100);
/// Snapshots are published at most this often (4 Hz).
const PUBLISH_PERIOD: Duration = Duration::from_millis(250);
/// The `.tlog` is flushed this often, so a crash loses at most this much.
const TLOG_FLUSH_PERIOD: Duration = Duration::from_secs(1);
/// Link events waiting for the main loop; a full queue slows the link down.
const EVENT_QUEUE: usize = 256;
/// Fast timer for the throttled streams below.
const FAST_PERIOD: Duration = Duration::from_millis(16);
/// Attitude for the HUD: at most 30 Hz.
const ATTITUDE_PERIOD: Duration = Duration::from_millis(33);
/// Console messages are batched at 5 Hz.
const MESSAGE_PERIOD: Duration = Duration::from_millis(200);
/// Message batches a slow subscriber may fall behind before it is resynced.
const MESSAGE_QUEUE: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    pub core: CoreConfig,
    /// Where `.tlog` files go; `None` disables recording.
    pub tlog_dir: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DriverError {
    #[error("the GCS core is not running")]
    Stopped,
}

#[derive(Debug)]
enum Request {
    OpenLink {
        id: LinkId,
        request: LinkRequest,
    },
    AddOutput {
        id: LinkId,
        config: OutputConfig,
    },
    Close {
        id: LinkId,
    },
    SetGcsSystemId(u8),
    SetTlogDir(Option<PathBuf>),
    Action {
        system_id: u8,
        action: VehicleAction,
        reply: oneshot::Sender<ActionResult>,
    },
    StopMotorTests,
    Mission {
        system_id: u8,
        op: MissionOp,
        reply: oneshot::Sender<MissionResult>,
    },
    CancelMission {
        system_id: u8,
    },
    PageStreams {
        system_id: u8,
        group: StreamGroup,
        enabled: bool,
    },
    Inspect(InspectRequest),
    Params {
        system_id: u8,
        op: ParamOp,
        reply: oneshot::Sender<ParamResult>,
    },
    ParamSet {
        system_id: u8,
        name: String,
        value: f64,
        held: bool,
        reply: oneshot::Sender<ParamSetResult>,
    },
    OsdMenu {
        system_id: u8,
        screen: u8,
        op: OsdMenuOp,
        reply: oneshot::Sender<OsdMenuResult>,
    },
    ListLogs {
        system_id: u8,
        reply: oneshot::Sender<LogListResult>,
    },
    DownloadLog {
        system_id: u8,
        log: VehicleLog,
        path: PathBuf,
        reply: oneshot::Sender<LogDownloadResult>,
    },
    CancelLogs {
        system_id: u8,
    },
    Files {
        system_id: u8,
        op: FileOp,
        reply: FileReply,
    },
    CancelFiles {
        system_id: u8,
    },
}

/// What the inspector page asks for. Each opening is a session, so a page
/// that closes late cannot end the next one.
#[derive(Debug)]
enum InspectRequest {
    Open(u32),
    Close(u32),
    CloseAny,
    Select(Option<MessageKey>),
    Clear,
}

/// The inspector's view of the traffic and the session it belongs to;
/// `None` while no page is open.
pub type InspectorFeed = Option<(u32, InspectorSnapshot)>;

/// The console backlog and a feed of new or updated messages.
#[derive(Debug)]
struct MessageHub {
    backlog: Vec<StatusMessage>,
    feed: broadcast::Sender<Vec<StatusMessage>>,
}

#[derive(Debug, Clone)]
struct SharedMessages(Arc<Mutex<MessageHub>>);

impl SharedMessages {
    fn new() -> Self {
        let (feed, _) = broadcast::channel(MESSAGE_QUEUE);
        Self(Arc::new(Mutex::new(MessageHub {
            backlog: Vec::new(),
            feed,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, MessageHub> {
        // A panic while holding the lock leaves valid data behind.
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A cheap, cloneable handle to the running core.
#[derive(Debug, Clone)]
pub struct GcsHandle {
    requests: mpsc::UnboundedSender<Request>,
    snapshots: watch::Receiver<GcsSnapshot>,
    inspector: watch::Receiver<InspectorFeed>,
    attitude: watch::Receiver<Vec<AttitudeSample>>,
    messages: SharedMessages,
    next_id: Arc<AtomicU32>,
}

impl GcsHandle {
    /// Starts the core. Must be called inside a tokio runtime.
    pub fn spawn(config: DriverConfig) -> Self {
        let (requests, rx) = mpsc::unbounded_channel();
        let (snapshot_tx, snapshots) = watch::channel(GcsSnapshot::default());
        let (attitude_tx, attitude) = watch::channel(Vec::new());
        let (inspector_tx, inspector) = watch::channel(None);
        let messages = SharedMessages::new();
        let outputs = Outputs {
            snapshot: snapshot_tx,
            inspector: inspector_tx,
            attitude: attitude_tx,
            messages: messages.clone(),
        };
        tokio::spawn(Driver::new(config, outputs).run(rx));
        Self {
            requests,
            snapshots,
            inspector,
            attitude,
            messages,
            next_id: Arc::new(AtomicU32::new(1)),
        }
    }

    fn request(&self, request: Request) -> Result<(), DriverError> {
        self.requests.send(request).map_err(|_| DriverError::Stopped)
    }

    fn allocate_id(&self) -> LinkId {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Opens a vehicle link; it reconnects by itself until closed.
    pub fn open_link(&self, request: LinkRequest) -> Result<LinkId, DriverError> {
        let id = self.allocate_id();
        self.request(Request::OpenLink { id, request })?;
        Ok(id)
    }

    /// Starts forwarding vehicle traffic to another tool.
    pub fn add_output(&self, config: OutputConfig) -> Result<LinkId, DriverError> {
        let id = self.allocate_id();
        self.request(Request::AddOutput { id, config })?;
        Ok(id)
    }

    /// Closes a link or an output.
    pub fn close(&self, id: LinkId) -> Result<(), DriverError> {
        self.request(Request::Close { id })
    }

    pub fn set_gcs_system_id(&self, system_id: u8) -> Result<(), DriverError> {
        self.request(Request::SetGcsSystemId(system_id))
    }

    /// Changes where the next `.tlog` goes (`None`: stop recording).
    pub fn set_tlog_dir(&self, dir: Option<PathBuf>) -> Result<(), DriverError> {
        self.request(Request::SetTlogDir(dir))
    }

    pub fn subscribe(&self) -> watch::Receiver<GcsSnapshot> {
        self.snapshots.clone()
    }

    /// Asks a vehicle to do something and waits for the outcome (the ACK of
    /// every command it takes, or a timeout).
    pub async fn vehicle_action(
        &self,
        system_id: u8,
        action: VehicleAction,
    ) -> Result<ActionResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Action {
            system_id,
            action,
            reply,
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Stops every motor that may run by a motor test, on every vehicle. The
    /// app calls it when its window is no longer the one in front (ADR 0033).
    pub fn stop_motor_tests(&self) -> Result<(), DriverError> {
        self.request(Request::StopMotorTests)
    }

    /// Uploads (and verifies) or downloads a mission, fence or rally list and
    /// waits for the outcome. Progress shows in the vehicle's snapshot.
    pub async fn mission(&self, system_id: u8, op: MissionOp) -> Result<MissionResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Mission { system_id, op, reply })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Stops the transfer running with a vehicle; it ends as cancelled.
    pub fn cancel_mission(&self, system_id: u8) -> Result<(), DriverError> {
        self.request(Request::CancelMission { system_id })
    }

    /// Asks for a group of messages only some pages show (sensors, servo
    /// outputs) while such a page is open, or puts them back to the
    /// vehicle's own rate. Kept across reconnects and reboots until turned off.
    pub fn set_page_streams(
        &self,
        system_id: u8,
        group: StreamGroup,
        enabled: bool,
    ) -> Result<(), DriverError> {
        self.request(Request::PageStreams {
            system_id,
            group,
            enabled,
        })
    }

    /// Downloads every parameter of a vehicle (progress shows in its
    /// snapshot), or returns the list downloaded last.
    pub async fn params(&self, system_id: u8, op: ParamOp) -> Result<ParamResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Params { system_id, op, reply })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Writes one parameter and waits until the vehicle confirmed the value
    /// (ADR 0007). The caller has already asked the pilot; `held` says that
    /// the pilot held the button, without which an armed vehicle is not
    /// written to (ADR 0028).
    pub async fn param_set(
        &self,
        system_id: u8,
        name: String,
        value: f64,
        held: bool,
    ) -> Result<ParamSetResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::ParamSet {
            system_id,
            name,
            value,
            held,
            reply,
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Reads or sets lines of an OSD parameter menu (ADR 0014); a set line
    /// is read back before this returns.
    pub async fn osd_menu(
        &self,
        system_id: u8,
        screen: u8,
        op: OsdMenuOp,
    ) -> Result<OsdMenuResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::OsdMenu {
            system_id,
            screen,
            op,
            reply,
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Reads the list of DataFlash logs on a vehicle (ADR 0015).
    pub async fn list_logs(&self, system_id: u8) -> Result<LogListResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::ListLogs { system_id, reply })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Downloads one log to `path`, which appears only once it is complete.
    pub async fn download_log(
        &self,
        system_id: u8,
        log: VehicleLog,
        path: PathBuf,
    ) -> Result<LogDownloadResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::DownloadLog {
            system_id,
            log,
            path,
            reply,
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Stops the log list or download running with a vehicle.
    pub fn cancel_logs(&self, system_id: u8) -> Result<(), DriverError> {
        self.request(Request::CancelLogs { system_id })
    }

    /// Reads one folder on a vehicle (ADR 0016). Also while armed.
    pub async fn list_files(&self, system_id: u8, path: String) -> Result<FileListResult, DriverError> {
        self.read_folders(system_id, FileOp::List { path }).await
    }

    /// Reads everything inside these folders, at any depth.
    pub async fn search_files(
        &self,
        system_id: u8,
        folders: Vec<String>,
    ) -> Result<FileListResult, DriverError> {
        self.read_folders(system_id, FileOp::Search { folders }).await
    }

    async fn read_folders(&self, system_id: u8, op: FileOp) -> Result<FileListResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Files {
            system_id,
            op,
            reply: FileReply::List(reply),
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Downloads one file to `target`, which appears only once it is complete.
    pub async fn download_file(
        &self,
        system_id: u8,
        path: String,
        target: PathBuf,
    ) -> Result<FileDownloadResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Files {
            system_id,
            op: FileOp::Download { path },
            reply: FileReply::Download {
                sink: FileSink::new(target),
                reply,
            },
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Stores a file on a vehicle and checks it there. Without `replace`, a
    /// file that is already there stays.
    pub async fn upload_file(
        &self,
        system_id: u8,
        path: String,
        data: Vec<u8>,
        replace: bool,
    ) -> Result<FileChangeResult, DriverError> {
        self.write_files(system_id, FileOp::Upload { path, data, replace })
            .await
    }

    /// Deletes, renames or makes folders on a vehicle.
    pub async fn change_files(
        &self,
        system_id: u8,
        change: FileChange,
    ) -> Result<FileChangeResult, DriverError> {
        self.write_files(system_id, FileOp::Change(change)).await
    }

    async fn write_files(&self, system_id: u8, op: FileOp) -> Result<FileChangeResult, DriverError> {
        let (reply, answer) = oneshot::channel();
        self.request(Request::Files {
            system_id,
            op,
            reply: FileReply::Change(reply),
        })?;
        answer.await.map_err(|_| DriverError::Stopped)
    }

    /// Stops the file request running with a vehicle.
    pub fn cancel_files(&self, system_id: u8) -> Result<(), DriverError> {
        self.request(Request::CancelFiles { system_id })
    }

    /// Starts watching the MAVLink traffic for the inspector page, from
    /// zero. The feed updates at 4 Hz until [`Self::close_inspector`] or the
    /// next opening, which starts another session. Nothing is sent.
    pub fn open_inspector(&self) -> Result<(u32, watch::Receiver<InspectorFeed>), DriverError> {
        let session = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.request(Request::Inspect(InspectRequest::Open(session)))?;
        Ok((session, self.inspector.clone()))
    }

    /// Stops watching, if `session` is still the current one.
    pub fn close_inspector(&self, session: u32) -> Result<(), DriverError> {
        self.request(Request::Inspect(InspectRequest::Close(session)))
    }

    /// Stops watching for whichever page is open: the UI was (re)loaded, so
    /// that page is gone without having closed it.
    pub fn reset_inspector(&self) -> Result<(), DriverError> {
        self.request(Request::Inspect(InspectRequest::CloseAny))
    }

    /// Picks the message whose fields the feed carries.
    pub fn inspect_message(&self, key: Option<MessageKey>) -> Result<(), DriverError> {
        self.request(Request::Inspect(InspectRequest::Select(key)))
    }

    /// Counts from zero again.
    pub fn clear_inspector(&self) -> Result<(), DriverError> {
        self.request(Request::Inspect(InspectRequest::Clear))
    }

    /// Fresh attitude samples, at most 30 Hz.
    pub fn subscribe_attitude(&self) -> watch::Receiver<Vec<AttitudeSample>> {
        self.attitude.clone()
    }

    /// The console backlog (oldest first) and a feed of new or updated
    /// messages. Both are taken under one lock, so nothing falls in between.
    pub fn subscribe_messages(&self) -> (Vec<StatusMessage>, broadcast::Receiver<Vec<StatusMessage>>) {
        let hub = self.messages.lock();
        (hub.backlog.clone(), hub.feed.subscribe())
    }

    /// The console backlog, for a subscriber that fell behind.
    pub fn message_backlog(&self) -> Vec<StatusMessage> {
        self.messages.lock().backlog.clone()
    }
}

/// Where the driver publishes.
struct Outputs {
    snapshot: watch::Sender<GcsSnapshot>,
    inspector: watch::Sender<InspectorFeed>,
    attitude: watch::Sender<Vec<AttitudeSample>>,
    messages: SharedMessages,
}

#[derive(Debug)]
enum LinkEvent {
    Opened,
    Failed(String),
    Received {
        bytes: usize,
        crc_errors: u64,
        frames: Vec<RawFrame>,
    },
}

#[derive(Debug)]
struct LinkTask {
    generation: u64,
    outbound: mpsc::UnboundedSender<RawFrame>,
    abort: AbortHandle,
}

struct Tlog {
    path: PathBuf,
    writer: TlogWriter<BufWriter<File>>,
    last_flush: Instant,
}

/// Who waits for a log request, and where a download is stored.
enum LogReply {
    List(oneshot::Sender<LogListResult>),
    Download {
        sink: FileSink,
        reply: oneshot::Sender<LogDownloadResult>,
    },
}

impl LogReply {
    fn finish(self, outcome: LogOutcome) {
        match (self, outcome) {
            (Self::List(reply), LogOutcome::Listed(logs)) => {
                let _ = reply.send(LogListResult::Done { logs });
            }
            (Self::List(reply), LogOutcome::Failed(error)) => {
                let _ = reply.send(LogListResult::Failed { error });
            }
            (Self::Download { sink, reply }, LogOutcome::Downloaded { bytes, shorter }) => {
                let result = match sink.finish() {
                    Ok(file_name) => {
                        tracing::info!(file = %file_name, bytes, shorter, "log downloaded");
                        LogDownloadResult::Done {
                            file_name,
                            bytes,
                            shorter,
                        }
                    }
                    Err(error) => LogDownloadResult::Failed {
                        error: LogError::Disk {
                            message: error.to_string(),
                        },
                    },
                };
                let _ = reply.send(result);
            }
            (Self::Download { sink, reply }, LogOutcome::Failed(error)) => {
                // Removes the unfinished file before anyone hears of the end.
                drop(sink);
                let _ = reply.send(LogDownloadResult::Failed { error });
            }
            (Self::List(_), LogOutcome::Downloaded { .. })
            | (Self::Download { .. }, LogOutcome::Listed(_)) => {
                tracing::error!("a log request ended with the wrong kind of result");
            }
        }
    }
}

/// Who waits for a file request, and where a download is stored.
#[derive(Debug)]
enum FileReply {
    List(oneshot::Sender<FileListResult>),
    Download {
        sink: FileSink,
        reply: oneshot::Sender<FileDownloadResult>,
    },
    Change(oneshot::Sender<FileChangeResult>),
}

impl FileReply {
    fn finish(self, outcome: FileOutcome) {
        match (self, outcome) {
            (Self::List(reply), FileOutcome::Listed(files)) => {
                let _ = reply.send(FileListResult::Done { files });
            }
            (Self::List(reply), FileOutcome::Failed { error, .. }) => {
                let _ = reply.send(FileListResult::Failed { error });
            }
            (Self::Download { sink, reply }, FileOutcome::Downloaded { bytes }) => {
                let result = match sink.finish() {
                    Ok(file_name) => {
                        tracing::info!(file = %file_name, bytes, "file downloaded");
                        FileDownloadResult::Done { file_name, bytes }
                    }
                    Err(error) => FileDownloadResult::Failed {
                        error: FileError::Disk {
                            message: error.to_string(),
                        },
                    },
                };
                let _ = reply.send(result);
            }
            (Self::Download { sink, reply }, FileOutcome::Failed { error, .. }) => {
                // Removes the unfinished file before anyone hears of the end.
                drop(sink);
                let _ = reply.send(FileDownloadResult::Failed { error });
            }
            (Self::Change(reply), FileOutcome::Changed) => {
                let _ = reply.send(FileChangeResult::Done);
            }
            (Self::Change(reply), FileOutcome::Failed { error, done }) => {
                let _ = reply.send(FileChangeResult::Failed { error, done });
            }
            _ => tracing::error!("a file request ended with the wrong kind of result"),
        }
    }
}

struct Driver {
    core: Core,
    outputs: Outputs,
    replies: HashMap<u64, oneshot::Sender<ActionResult>>,
    mission_replies: HashMap<u64, oneshot::Sender<MissionResult>>,
    param_replies: HashMap<u64, oneshot::Sender<ParamResult>>,
    param_set_replies: HashMap<u64, oneshot::Sender<ParamSetResult>>,
    osd_menu_replies: HashMap<u64, oneshot::Sender<OsdMenuResult>>,
    log_replies: HashMap<u64, LogReply>,
    file_replies: HashMap<u64, FileReply>,
    /// File downloads whose bytes could not be stored, until the core knows.
    file_failures: Vec<(u64, String)>,
    /// Downloads whose file could not be written, to be stopped.
    log_failures: Vec<(u64, String)>,
    next_request: u64,
    /// The open inspector page's session.
    inspecting: Option<u32>,
    attitude: Throttle,
    pending_attitude: Vec<AttitudeSample>,
    message_batch: BTreeMap<u32, StatusMessage>,
    message_throttle: Throttle,
    tasks: HashMap<LinkId, LinkTask>,
    generation: u64,
    events_tx: mpsc::Sender<(LinkId, u64, LinkEvent)>,
    events_rx: mpsc::Receiver<(LinkId, u64, LinkEvent)>,
    tlog_dir: Option<PathBuf>,
    tlog: Option<Tlog>,
    /// Set when opening the tlog failed, so it is not retried per frame.
    tlog_failed: bool,
}

impl Driver {
    fn new(config: DriverConfig, outputs: Outputs) -> Self {
        let (events_tx, events_rx) = mpsc::channel(EVENT_QUEUE);
        Self {
            core: Core::new(CoreConfig {
                ftp_first_seq: random_seq(),
                ..config.core
            }),
            outputs,
            replies: HashMap::new(),
            mission_replies: HashMap::new(),
            param_replies: HashMap::new(),
            param_set_replies: HashMap::new(),
            osd_menu_replies: HashMap::new(),
            log_replies: HashMap::new(),
            file_replies: HashMap::new(),
            file_failures: Vec::new(),
            log_failures: Vec::new(),
            next_request: 1,
            inspecting: None,
            attitude: Throttle::new(ATTITUDE_PERIOD),
            pending_attitude: Vec::new(),
            message_batch: BTreeMap::new(),
            message_throttle: Throttle::new(MESSAGE_PERIOD),
            tasks: HashMap::new(),
            generation: 0,
            events_tx,
            events_rx,
            tlog_dir: config.tlog_dir,
            tlog: None,
            tlog_failed: false,
        }
    }

    async fn run(mut self, mut requests: mpsc::UnboundedReceiver<Request>) {
        let mut tick = interval(TICK_PERIOD);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut publish = interval(PUBLISH_PERIOD);
        publish.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut fast = interval(FAST_PERIOD);
        fast.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let input = tokio::select! {
                request = requests.recv() => match request {
                    None => break,
                    Some(request) => match self.request_input(request) {
                        Some(input) => input,
                        None => continue,
                    },
                },
                Some((id, generation, event)) = self.events_rx.recv() => {
                    // Events from a task that was replaced or closed are stale.
                    if self.tasks.get(&id).is_none_or(|t| t.generation != generation) {
                        continue;
                    }
                    match event {
                        LinkEvent::Opened => Input::Opened { id },
                        LinkEvent::Failed(error) => {
                            self.tasks.remove(&id);
                            Input::Failed { id, error }
                        }
                        LinkEvent::Received { bytes, crc_errors, frames } => {
                            Input::Received { id, bytes, crc_errors, frames }
                        }
                    }
                }
                _ = tick.tick() => Input::Tick,
                _ = publish.tick() => {
                    self.publish();
                    continue;
                }
                _ = fast.tick() => {
                    self.publish_fast(Instant::now());
                    continue;
                }
            };
            let user_request = matches!(
                input,
                Input::OpenLink { .. }
                    | Input::AddOutput { .. }
                    | Input::Close { .. }
                    | Input::Mission { .. }
                    | Input::CancelMission { .. }
                    | Input::Params { .. }
                    | Input::ParamSet { .. }
                    | Input::OsdMenu { .. }
                    | Input::Logs { .. }
                    | Input::CancelLogs { .. }
                    | Input::Files { .. }
                    | Input::CancelFiles { .. }
            );
            let now = Instant::now();
            let actions = self.core.handle(input, now.into_std());
            for action in actions {
                self.perform(action);
            }
            for (request_id, message) in std::mem::take(&mut self.log_failures) {
                let failed = Input::LogStorageFailed { request_id, message };
                for action in self.core.handle(failed, now.into_std()) {
                    self.perform(action);
                }
            }
            for (request_id, message) in std::mem::take(&mut self.file_failures) {
                let failed = Input::FileStorageFailed { request_id, message };
                for action in self.core.handle(failed, now.into_std()) {
                    self.perform(action);
                }
            }
            self.maintain_tlog(now);
            if user_request {
                self.publish(); // answer the UI at once
            }
        }
        for task in self.tasks.values() {
            task.abort.abort();
        }
        self.close_tlog();
        tracing::info!("GCS core stopped");
    }

    fn request_input(&mut self, request: Request) -> Option<Input> {
        Some(match request {
            Request::OpenLink { id, request } => Input::OpenLink { id, request },
            Request::AddOutput { id, config } => Input::AddOutput { id, config },
            Request::Close { id } => Input::Close { id },
            Request::SetGcsSystemId(system_id) => Input::SetGcsSystemId(system_id),
            Request::StopMotorTests => Input::StopMotorTests,
            Request::Action {
                system_id,
                action,
                reply,
            } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.replies.insert(request_id, reply);
                Input::VehicleAction {
                    request_id,
                    system_id,
                    action,
                }
            }
            Request::Mission { system_id, op, reply } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.mission_replies.insert(request_id, reply);
                Input::Mission {
                    request_id,
                    system_id,
                    op,
                }
            }
            Request::CancelMission { system_id } => Input::CancelMission { system_id },
            Request::Inspect(request) => {
                self.inspect(request);
                return None;
            }
            Request::PageStreams {
                system_id,
                group,
                enabled,
            } => Input::PageStreams {
                system_id,
                group,
                enabled,
            },
            Request::Params { system_id, op, reply } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.param_replies.insert(request_id, reply);
                Input::Params {
                    request_id,
                    system_id,
                    op,
                }
            }
            Request::ParamSet {
                system_id,
                name,
                value,
                held,
                reply,
            } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.param_set_replies.insert(request_id, reply);
                Input::ParamSet {
                    request_id,
                    system_id,
                    name,
                    value,
                    held,
                }
            }
            Request::OsdMenu {
                system_id,
                screen,
                op,
                reply,
            } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.osd_menu_replies.insert(request_id, reply);
                Input::OsdMenu {
                    request_id,
                    system_id,
                    screen,
                    op,
                }
            }
            Request::ListLogs { system_id, reply } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.log_replies.insert(request_id, LogReply::List(reply));
                Input::Logs {
                    request_id,
                    system_id,
                    op: LogOp::List,
                }
            }
            Request::DownloadLog {
                system_id,
                log,
                path,
                reply,
            } => {
                let request_id = self.next_request;
                self.next_request += 1;
                let sink = FileSink::new(path);
                self.log_replies
                    .insert(request_id, LogReply::Download { sink, reply });
                Input::Logs {
                    request_id,
                    system_id,
                    op: LogOp::Download(log),
                }
            }
            Request::CancelLogs { system_id } => Input::CancelLogs { system_id },
            Request::Files { system_id, op, reply } => {
                let request_id = self.next_request;
                self.next_request += 1;
                self.file_replies.insert(request_id, reply);
                Input::Files {
                    request_id,
                    system_id,
                    op,
                }
            }
            Request::CancelFiles { system_id } => Input::CancelFiles { system_id },
            Request::SetTlogDir(dir) => {
                if dir != self.tlog_dir {
                    self.close_tlog();
                    self.tlog_dir = dir;
                    self.tlog_failed = false;
                }
                return None;
            }
        })
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Open { id, config } => self.spawn_link(id, config),
            Action::Close { id } => {
                if let Some(task) = self.tasks.remove(&id) {
                    task.abort.abort();
                }
            }
            Action::Send { id, frame } => {
                if let Some(task) = self.tasks.get(&id) {
                    // A closed receiver means the task just ended; its
                    // failure event is on the way.
                    let _ = task.outbound.send(frame);
                }
            }
            Action::Record { frame } => self.record(&frame),
            Action::ActionDone { request_id, result } => {
                if let Some(reply) = self.replies.remove(&request_id) {
                    // The UI may have stopped waiting; that is fine.
                    let _ = reply.send(result);
                }
            }
            Action::MissionDone { request_id, result } => {
                if let Some(reply) = self.mission_replies.remove(&request_id) {
                    let _ = reply.send(result);
                }
            }
            Action::ParamsDone { request_id, result } => {
                if let Some(reply) = self.param_replies.remove(&request_id) {
                    let _ = reply.send(result);
                }
            }
            Action::ParamSetDone { request_id, result } => {
                if let Some(reply) = self.param_set_replies.remove(&request_id) {
                    let _ = reply.send(result);
                }
            }
            Action::OsdMenuDone { request_id, result } => {
                if let Some(reply) = self.osd_menu_replies.remove(&request_id) {
                    let _ = reply.send(result);
                }
            }
            Action::LogData {
                request_id,
                offset,
                bytes,
            } => {
                if let Some(LogReply::Download { sink, .. }) = self.log_replies.get_mut(&request_id)
                    && let Err(error) = sink.write(offset, &bytes)
                {
                    tracing::error!(%error, "cannot write the downloaded log");
                    self.log_failures.push((request_id, error.to_string()));
                }
            }
            Action::LogsDone { request_id, outcome } => {
                if let Some(reply) = self.log_replies.remove(&request_id) {
                    // Waits until a large file is on the disk; the heartbeat
                    // and telemetry must not wait with it.
                    tokio::task::spawn_blocking(move || reply.finish(outcome));
                }
            }
            Action::FileData {
                request_id,
                offset,
                bytes,
            } => {
                if let Some(FileReply::Download { sink, .. }) = self.file_replies.get_mut(&request_id)
                    && let Err(error) = sink.write(offset, &bytes)
                {
                    tracing::error!(%error, "cannot write the downloaded file");
                    self.file_failures.push((request_id, error.to_string()));
                }
            }
            Action::FilesDone { request_id, outcome } => {
                if let Some(reply) = self.file_replies.remove(&request_id) {
                    // Waits for the disk, as above.
                    tokio::task::spawn_blocking(move || reply.finish(outcome));
                }
            }
            Action::Message(message) => {
                self.message_batch.insert(message.seq, message);
                self.message_throttle.mark();
            }
        }
    }

    /// The throttled fast streams: attitude (30 Hz) and messages (5 Hz).
    fn publish_fast(&mut self, now: Instant) {
        let fresh = self.core.take_attitude();
        if !fresh.is_empty() {
            for sample in fresh {
                self.pending_attitude.retain(|s| s.system_id != sample.system_id);
                self.pending_attitude.push(sample);
            }
            self.attitude.mark();
        }
        let now = now.into_std();
        if self.attitude.ready(now) {
            self.outputs
                .attitude
                .send_replace(std::mem::take(&mut self.pending_attitude));
        }
        if self.message_throttle.ready(now) {
            let batch: Vec<StatusMessage> = std::mem::take(&mut self.message_batch).into_values().collect();
            let mut hub = self.outputs.messages.lock();
            hub.backlog = self.core.messages();
            // No receiver is fine: nobody has the console open.
            let _ = hub.feed.send(batch);
        }
    }

    fn spawn_link(&mut self, id: LinkId, config: LinkConfig) {
        if let Some(old) = self.tasks.remove(&id) {
            old.abort.abort();
        }
        self.generation += 1;
        let generation = self.generation;
        let (outbound, outbound_rx) = mpsc::unbounded_channel();
        let events = self.events_tx.clone();
        let handle = tokio::spawn(run_link(id, generation, config, events, outbound_rx));
        self.tasks.insert(
            id,
            LinkTask {
                generation,
                outbound,
                abort: handle.abort_handle(),
            },
        );
    }

    /// Not an [`Input`]: it changes nothing the core does.
    fn inspect(&mut self, request: InspectRequest) {
        match request {
            InspectRequest::Open(session) => {
                self.inspecting = Some(session);
                self.core.set_inspecting(true);
            }
            InspectRequest::Close(session) if self.inspecting == Some(session) => {
                self.inspecting = None;
                self.core.set_inspecting(false);
            }
            InspectRequest::CloseAny if self.inspecting.is_some() => {
                self.inspecting = None;
                self.core.set_inspecting(false);
            }
            InspectRequest::Close(_) | InspectRequest::CloseAny => return,
            InspectRequest::Select(key) => {
                if let Some(inspector) = self.core.inspector_mut() {
                    inspector.select(key);
                }
            }
            InspectRequest::Clear => {
                if let Some(inspector) = self.core.inspector_mut() {
                    inspector.clear();
                }
            }
        }
        self.publish_inspector(); // answer the page at once
    }

    fn publish_inspector(&self) {
        let snapshot = self.core.inspector_snapshot(Instant::now().into_std());
        self.outputs.inspector.send_replace(self.inspecting.zip(snapshot));
    }

    fn publish(&self) {
        if self.inspecting.is_some() {
            self.publish_inspector();
        }
        let mut snapshot = self.core.snapshot(Instant::now().into_std());
        snapshot.tlog = self.tlog.as_ref().map(|t| TlogInfo {
            path: t.path.to_string_lossy().into_owned(),
            bytes: t.writer.bytes_written() as f64,
        });
        // With no vehicle nothing changes for minutes: do not wake the UI then.
        self.outputs.snapshot.send_if_modified(|last| {
            let changed = *last != snapshot;
            if changed {
                *last = snapshot;
            }
            changed
        });
    }

    // ---- .tlog ------------------------------------------------------------

    fn record(&mut self, frame: &RawFrame) {
        if self.tlog.is_none()
            && !self.tlog_failed
            && let Some(dir) = self.tlog_dir.clone()
        {
            match open_tlog(&dir, SystemTime::now()) {
                Ok(tlog) => {
                    tracing::info!(path = %tlog.path.display(), "recording telemetry log");
                    self.tlog = Some(tlog);
                }
                Err(error) => {
                    tracing::error!(dir = %dir.display(), %error, "cannot create telemetry log");
                    self.tlog_failed = true;
                }
            }
        }
        let Some(tlog) = self.tlog.as_mut() else { return };
        if let Err(error) = tlog.writer.write_frame(unix_time_us(SystemTime::now()), frame) {
            tracing::error!(%error, "telemetry log write failed; recording stopped");
            self.tlog = None;
            self.tlog_failed = true;
        }
    }

    fn maintain_tlog(&mut self, now: Instant) {
        if self.core.is_idle() {
            // The session ended: the next connection starts a new log.
            self.close_tlog();
            self.tlog_failed = false;
            return;
        }
        if let Some(tlog) = self
            .tlog
            .as_mut()
            .filter(|t| now.duration_since(t.last_flush) >= TLOG_FLUSH_PERIOD)
        {
            tlog.last_flush = now;
            if let Err(error) = tlog.writer.flush() {
                tracing::error!(%error, "telemetry log flush failed");
            }
        }
    }

    fn close_tlog(&mut self) {
        if let Some(mut tlog) = self.tlog.take() {
            if let Err(error) = tlog.writer.flush() {
                tracing::error!(%error, "telemetry log flush failed");
            }
            tracing::info!(path = %tlog.path.display(), bytes = tlog.writer.bytes_written(), "telemetry log closed");
        }
    }
}

/// One transport, from opening to failure. Restarted by the core on failure.
async fn run_link(
    id: LinkId,
    generation: u64,
    config: LinkConfig,
    events: mpsc::Sender<(LinkId, u64, LinkEvent)>,
    mut outbound: mpsc::UnboundedReceiver<RawFrame>,
) {
    let report = |event| {
        let events = events.clone();
        async move {
            // The main loop is gone only when the core shut down.
            let _ = events.send((id, generation, event)).await;
        }
    };
    let mut transport = match Transport::open(&config).await {
        Ok(transport) => transport,
        Err(error) => return report(LinkEvent::Failed(error.to_string())).await,
    };
    report(LinkEvent::Opened).await;

    let mut buf = vec![0u8; RECV_BUFFER_LEN];
    let mut splitter = FrameSplitter::new();
    let mut crc_errors_seen = 0;
    loop {
        tokio::select! {
            received = transport.recv(&mut buf) => match received {
                Ok(0) => return report(LinkEvent::Failed(end_of_stream_message(&config).into())).await,
                Ok(bytes) => {
                    splitter.push(&buf[..bytes]);
                    let frames = std::iter::from_fn(|| splitter.next_frame()).collect();
                    let crc_errors = splitter.stats().crc_errors;
                    let new_crc_errors = crc_errors - crc_errors_seen;
                    crc_errors_seen = crc_errors;
                    report(LinkEvent::Received { bytes, crc_errors: new_crc_errors, frames }).await;
                }
                Err(error) => return report(LinkEvent::Failed(error.to_string())).await,
            },
            Some(frame) = outbound.recv() => {
                if let Err(error) = transport.send(frame.bytes()).await {
                    return report(LinkEvent::Failed(error.to_string())).await;
                }
            }
        }
    }
}

fn end_of_stream_message(config: &LinkConfig) -> &'static str {
    match config {
        LinkConfig::Replay { .. } => "end of log",
        _ => "connection closed by the other end",
    }
}

/// A number that differs at every start; the standard library seeds its hash
/// maps with one.
fn random_seq() -> u16 {
    RandomState::new().hash_one(()) as u16
}

fn open_tlog(dir: &Path, now: SystemTime) -> std::io::Result<Tlog> {
    fs::create_dir_all(dir)?;
    let mut path = dir.join(format!("{}.tlog", utc_file_stamp(now)));
    // Two sessions in the same second: add a counter.
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{}-{n}.tlog", utc_file_stamp(now)));
    }
    let file = File::create_new(&path)?;
    Ok(Tlog {
        path,
        writer: TlogWriter::new(BufWriter::new(file)),
        last_flush: Instant::now(),
    })
}

fn unix_time_us(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

/// `YYYY-MM-DD_HH-MM-SS` in UTC: sortable, and valid in file names everywhere.
pub fn utc_file_stamp(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}_{:02}-{:02}-{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a proleptic Gregorian date
/// (H. Hinnant, "chrono-Compatible Low-Level Date Algorithms").
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_file_stamps() {
        assert_eq!(utc_file_stamp(UNIX_EPOCH), "1970-01-01_00-00-00");
        // 2026-12-11 13:45:07 UTC
        let t = UNIX_EPOCH + Duration::from_secs(1_796_996_707);
        assert_eq!(utc_file_stamp(t), "2026-12-11_13-45-07");
        // Leap day.
        let t = UNIX_EPOCH + Duration::from_secs(1_709_164_800);
        assert_eq!(utc_file_stamp(t), "2024-02-29_00-00-00");
    }
}
