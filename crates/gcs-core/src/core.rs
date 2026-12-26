//! The GCS core: a pure state machine that turns inputs (transport events,
//! received frames, user requests, clock ticks) into actions (open, send,
//! record). Time is passed in, so every behaviour is testable without I/O.
//! [`crate::driver`] runs it on tokio and performs the actions.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::MavlinkVersion;
use gcs_proto::codec::{FrameHeader, decode, encode};
use gcs_proto::dialect::{
    AUTOPILOT_VERSION_DATA, COMMAND_ACK_DATA, COMMAND_INT_DATA, FILE_TRANSFER_PROTOCOL_DATA, HEARTBEAT_DATA,
    LOG_DATA_DATA, MavAutopilot, MavCmd, MavMessage, MavModeFlag, MavResult, MavState, MavType,
    PARAM_ERROR_DATA, PARAM_REQUEST_READ_DATA, PARAM_VALUE_DATA,
};
use gcs_proto::frame::RawFrame;
use gcs_types::{
    ActionResult, ActionUnavailable, AttitudeSample, CommandRejection, FileError, GcsSnapshot, GcsWarning,
    InspectorSnapshot, LinkConfig, LinkId, LinkInfo, LinkRequest, LogError, MessageDirection, MissionError,
    MissionResult, OsdMenuError, OsdMenuOp, OsdMenuResult, OutputConfig, OutputInfo, ParamError, ParamList,
    ParamResult, ParamSetResult, StatusMessage, StreamGroup, UpdateBlocker, VehicleAction, VehicleClass,
};
use mavlink::types::CharArray;
use mavlink::{Message, MessageData};

use crate::actions::{self, Step, VehicleView};
use crate::calibration::Calibration;
use crate::commands::{
    ACK_TIMEOUT, CommandMessage, CommandOutcome, CommandPurpose, CommandTracker, MAX_ATTEMPTS,
};
use crate::dedup::Deduplicator;
use crate::disarmed_check::DisarmedCheck;
use crate::file_transfer::{self, FileJob, FileOp, FileOutcome};
use crate::ftp::Packet;
use crate::inspector::Inspector;
use crate::link_state::{DEFAULT_HEARTBEAT_TIMEOUT, LinkStateMachine, Transition};
use crate::log_transfer::{self, LogJob, LogOp, LogOutcome, LogStop};
use crate::missions::{self, MissionOp, Transfer};
use crate::motor_hold::{self, HoldStep, HoldTarget, MotorHold};
use crate::osd_menu::{MenuOutcome, MenuRequest, MenuStep};
use crate::param_write::{Write, WriteStep};
use crate::params::{self, Download, ParamOp};
use crate::stats::LinkStatsTracker;
use crate::statustext::{MessageLog, WallClock};
use crate::streams::{
    RateResult, StreamRate, StreamRequester, StreamStep, fallback_rate_hz, group_rates, group_reset_rates,
    profile_rates,
};
use crate::telemetry::TelemetryAggregator;
use crate::vehicles::{RegistryEvent, VehicleRegistry, is_starting};

/// `MAV_COMP_ID_MISSIONPLANNER`: the component id ground stations use.
pub const GCS_COMPONENT_ID: u8 = 190;
/// "Every system" as a target; no system has it as its own id.
const BROADCAST_SYSTEM_ID: u8 = 0;
/// GCS heartbeat period (<https://mavlink.io/en/services/heartbeat.html>).
pub const GCS_HEARTBEAT_PERIOD: Duration = Duration::from_secs(1);
/// `AUTOPILOT_VERSION` message id, for `MAV_CMD_REQUEST_MESSAGE`.
const AUTOPILOT_VERSION_ID: f32 = 148.0;
/// How often and how many times `Q_ENABLE` is asked for.
const PARAM_PROBE_PERIOD: Duration = Duration::from_millis(1500);
const PARAM_PROBE_ATTEMPTS: u8 = 3;
const Q_ENABLE: &str = "Q_ENABLE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreConfig {
    pub gcs_system_id: u8,
    pub heartbeat_timeout: Duration,
    /// Where the FTP sequence numbers of file jobs begin. Different at every
    /// start of the app, or the vehicle could take a request for the last one
    /// of the run before.
    pub ftp_first_seq: u16,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            gcs_system_id: gcs_types::settings::DEFAULT_GCS_SYSTEM_ID,
            heartbeat_timeout: DEFAULT_HEARTBEAT_TIMEOUT,
            ftp_first_seq: 0,
        }
    }
}

/// Something that happened.
#[derive(Debug)]
pub enum Input {
    OpenLink {
        id: LinkId,
        request: LinkRequest,
    },
    AddOutput {
        id: LinkId,
        config: OutputConfig,
    },
    /// Close a link or an output.
    Close {
        id: LinkId,
    },
    /// The transport of `id` opened.
    Opened {
        id: LinkId,
    },
    /// Opening failed, or an open transport failed or ended.
    Failed {
        id: LinkId,
        error: String,
    },
    /// Bytes arrived and were split into frames.
    Received {
        id: LinkId,
        bytes: usize,
        crc_errors: u64,
        frames: Vec<RawFrame>,
    },
    SetGcsSystemId(u8),
    /// The pilot asked for an action; answered with [`Action::ActionDone`].
    VehicleAction {
        request_id: u64,
        system_id: u8,
        action: VehicleAction,
    },
    /// The app's window is no longer the one in front: stop every motor that
    /// may run by a test of this GCS (ADR 0033).
    StopMotorTests,
    /// The pilot asked for a mission transfer; answered with
    /// [`Action::MissionDone`].
    Mission {
        request_id: u64,
        system_id: u8,
        op: MissionOp,
    },
    /// Stop the transfer running with a vehicle.
    CancelMission {
        system_id: u8,
    },
    /// A page that shows a [`StreamGroup`] opened (`true`) or closed
    /// (`false`): request or reset its messages
    /// ([`crate::streams::group_rates`]) on every live link of the vehicle,
    /// now and after each reconnect or reboot.
    PageStreams {
        system_id: u8,
        group: StreamGroup,
        enabled: bool,
    },
    /// The pilot asked for parameters; answered with [`Action::ParamsDone`].
    Params {
        request_id: u64,
        system_id: u8,
        op: ParamOp,
    },
    /// The pilot confirmed one parameter write; answered with
    /// [`Action::ParamSetDone`].
    ParamSet {
        request_id: u64,
        system_id: u8,
        name: String,
        value: f64,
        /// The pilot held the button, as an armed vehicle needs. Without it
        /// the write goes out only to a disarmed vehicle (ADR 0028).
        held: bool,
    },
    /// Read or set lines of an OSD parameter menu; answered with
    /// [`Action::OsdMenuDone`].
    OsdMenu {
        request_id: u64,
        system_id: u8,
        /// 5 or 6 (`OSD5_*`, `OSD6_*`).
        screen: u8,
        op: OsdMenuOp,
    },
    /// List the logs on the vehicle or download one; answered with
    /// [`Action::LogsDone`].
    Logs {
        request_id: u64,
        system_id: u8,
        op: LogOp,
    },
    /// Stop the log request running with a vehicle.
    CancelLogs {
        system_id: u8,
    },
    /// The driver could not store the bytes of a download.
    LogStorageFailed {
        request_id: u64,
        message: String,
    },
    /// Work on the files of a vehicle; answered with [`Action::FilesDone`].
    Files {
        request_id: u64,
        system_id: u8,
        op: FileOp,
    },
    /// Stop the file request running with a vehicle.
    CancelFiles {
        system_id: u8,
    },
    /// The driver could not store the bytes of a download.
    FileStorageFailed {
        request_id: u64,
        message: String,
    },
    Tick,
}

/// Something the driver must do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Open {
        id: LinkId,
        config: LinkConfig,
    },
    Close {
        id: LinkId,
    },
    Send {
        id: LinkId,
        frame: RawFrame,
    },
    /// Append to the session `.tlog`.
    Record {
        frame: RawFrame,
    },
    /// A pilot action finished.
    ActionDone {
        request_id: u64,
        result: ActionResult,
    },
    /// A mission transfer finished.
    MissionDone {
        request_id: u64,
        result: MissionResult,
    },
    /// A parameter request finished.
    ParamsDone {
        request_id: u64,
        result: ParamResult,
    },
    /// A parameter write finished.
    ParamSetDone {
        request_id: u64,
        result: ParamSetResult,
    },
    /// An OSD menu request finished.
    OsdMenuDone {
        request_id: u64,
        result: OsdMenuResult,
    },
    /// Bytes of a log download, to be stored at this offset.
    LogData {
        request_id: u64,
        offset: u32,
        bytes: Vec<u8>,
    },
    /// A log request finished.
    LogsDone {
        request_id: u64,
        outcome: LogOutcome,
    },
    /// Bytes of a file download, to be stored at this offset.
    FileData {
        request_id: u64,
        offset: u32,
        bytes: Vec<u8>,
    },
    /// A file request finished.
    FilesDone {
        request_id: u64,
        outcome: FileOutcome,
    },
    /// A new or updated vehicle message for the console.
    Message(StatusMessage),
}

#[derive(Debug)]
struct LinkEntry {
    request: LinkRequest,
    name: String,
    sm: LinkStateMachine,
    stats: LinkStatsTracker,
    tx_sequence: u8,
    error: Option<String>,
}

#[derive(Debug)]
struct OutputEntry {
    config: OutputConfig,
    open: bool,
    error: Option<String>,
    tx_frames: u64,
    rx_frames: u64,
}

#[derive(Debug, Clone, Copy)]
struct ParamProbe {
    attempts: u8,
    next_at: Instant,
}

/// A pilot action in progress: its remaining commands, sent one at a time.
#[derive(Debug)]
struct ActionRun {
    request_id: u64,
    system_id: u8,
    component_id: u8,
    link: LinkId,
    action: VehicleAction,
    view: VehicleView,
    steps: VecDeque<Step>,
    current: Option<MavCmd>,
}

/// A mission transfer in progress with one vehicle, on one link.
#[derive(Debug)]
struct MissionRun {
    request_id: u64,
    link: LinkId,
    component_id: u8,
    transfer: Transfer,
}

/// A parameter download in progress with one vehicle, on one link.
#[derive(Debug)]
struct ParamRun {
    request_ids: Vec<u64>,
    link: LinkId,
    component_id: u8,
    started: Instant,
    download: Download,
    /// Written while the download ran: it may hold their old values, so
    /// they are asked for again after it.
    written: Vec<String>,
}

/// A parameter write in progress with one vehicle (ADR 0007).
#[derive(Debug)]
struct WriteRun {
    request_id: u64,
    link: LinkId,
    component_id: u8,
    write: Write,
    held: bool,
    /// A `PARAM_SET` waits until the vehicle is known to be disarmed.
    check: Option<DisarmedCheck>,
}

/// An OSD menu request in progress with one vehicle (ADR 0014).
#[derive(Debug)]
struct MenuRun {
    request_id: u64,
    link: LinkId,
    component_id: u8,
    menu: MenuRequest,
    held: bool,
    /// An `OSD_PARAM_CONFIG` waits until the vehicle is known to be disarmed.
    check: Option<DisarmedCheck>,
}

/// A log list or download in progress with one vehicle (ADR 0015).
#[derive(Debug)]
struct FileRun {
    request_id: u64,
    link: LinkId,
    component_id: u8,
    job: FileJob,
}

#[derive(Debug)]
struct LogRun {
    request_id: u64,
    link: LinkId,
    component_id: u8,
    job: LogJob,
}

/// A vehicle's parameter list and where each name is in it.
#[derive(Debug)]
struct ParamStore {
    list: ParamList,
    by_name: HashMap<String, usize>,
}

impl ParamStore {
    fn new(list: ParamList) -> Self {
        let by_name = list
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.clone(), i))
            .collect();
        Self { list, by_name }
    }

    /// Applies a value the vehicle announced; true when it changed.
    fn update(&mut self, value: &PARAM_VALUE_DATA) -> bool {
        let fresh = params::from_param_value(value);
        let Some(p) = self
            .by_name
            .get(&fresh.name)
            .and_then(|&i| self.list.params.get_mut(i))
        else {
            return false;
        };
        if p.value == fresh.value {
            return false;
        }
        p.value = fresh.value;
        self.list.revision = self.list.revision.wrapping_add(1);
        true
    }

    fn get(&self, name: &str) -> Option<&gcs_types::Param> {
        self.by_name.get(name).and_then(|&i| self.list.params.get(i))
    }
}

#[derive(Debug)]
pub struct Core {
    config: CoreConfig,
    links: BTreeMap<LinkId, LinkEntry>,
    outputs: BTreeMap<LinkId, OutputEntry>,
    registry: VehicleRegistry,
    dedup: Deduplicator,
    commands: CommandTracker,
    streams: StreamRequester,
    /// Vehicles and the message groups a page asked for.
    page_streams: BTreeSet<(u8, StreamGroup)>,
    /// Vehicles whose running compass calibration keeps
    /// [`StreamGroup::Calibration`] coming, page open or not.
    calibration_streams: BTreeSet<u8>,
    /// Sensor calibrations ([`crate::calibration`]).
    calibrations: BTreeMap<u8, Calibration>,
    reboots: BTreeMap<u8, u32>,
    /// Watches the traffic while the inspector page is open.
    inspector: Option<Inspector>,
    /// Motor tests this GCS holds ([`crate::motor_hold`]).
    motor_holds: BTreeMap<u8, MotorHold>,
    /// The action run that started each vehicle's latest hold: the late
    /// outcome of an earlier start must not end it.
    motor_hold_runs: BTreeMap<u8, u64>,
    /// Vehicles that ended a hold themselves, and until when a keep-alive
    /// that crossed that end may have started the motor again.
    motor_crossings: BTreeMap<u8, Instant>,
    /// When each vehicle was last sent a motor test that spins, held or not.
    motor_spun: BTreeMap<u8, Instant>,
    /// Vehicles this GCS is arming or just armed, until a heartbeat should
    /// have shown it ([`actions::ARM_HEARTBEAT_GRACE`]).
    arming: BTreeMap<u8, Instant>,
    warnings: Vec<GcsWarning>,
    q_probes: HashMap<u8, ParamProbe>,
    last_gcs_heartbeat: Option<Instant>,
    telemetry: TelemetryAggregator,
    messages: MessageLog,
    runs: BTreeMap<u64, ActionRun>,
    next_run: u64,
    /// Mission transfers by vehicle system id: one at a time per vehicle.
    transfers: BTreeMap<u8, MissionRun>,
    /// Parameter downloads by vehicle system id: one at a time per vehicle.
    param_runs: BTreeMap<u8, ParamRun>,
    /// Parameter writes by vehicle system id: one at a time per vehicle.
    param_writes: BTreeMap<u8, WriteRun>,
    /// OSD menu requests by vehicle system id: one at a time per vehicle.
    menu_runs: BTreeMap<u8, MenuRun>,
    /// Log requests by vehicle system id: one at a time per vehicle.
    log_runs: BTreeMap<u8, LogRun>,
    /// Downloads stopped early, by the link they ran on.
    log_stops: BTreeMap<(u8, LinkId), LogStop>,
    file_runs: BTreeMap<u8, FileRun>,
    /// The last FTP sequence number of the file jobs.
    last_file_seq: BTreeMap<u8, u16>,
    /// The MAVLink id for the next menu request; never reused in a session,
    /// so a late reply cannot answer another request.
    next_menu_id: u32,
    /// The last parameter list downloaded from each vehicle, until the
    /// vehicle's last link is closed.
    param_lists: BTreeMap<u8, ParamStore>,
    /// The last revision of a list that was dropped, by vehicle: the next one
    /// counts on from it, so no list looks older than one from before.
    param_revisions: BTreeMap<u8, u32>,
    /// FTP session number for the next download (any value works; a new
    /// one keeps replies to an abandoned download out of the next).
    next_ftp_session: u8,
    actions: Vec<Action>,
}

impl Core {
    pub fn new(config: CoreConfig) -> Self {
        Self {
            config,
            links: BTreeMap::new(),
            outputs: BTreeMap::new(),
            registry: VehicleRegistry::new(),
            dedup: Deduplicator::new(),
            commands: CommandTracker::new(),
            streams: StreamRequester::new(),
            page_streams: BTreeSet::new(),
            calibration_streams: BTreeSet::new(),
            calibrations: BTreeMap::new(),
            reboots: BTreeMap::new(),
            inspector: None,
            motor_holds: BTreeMap::new(),
            motor_hold_runs: BTreeMap::new(),
            motor_crossings: BTreeMap::new(),
            motor_spun: BTreeMap::new(),
            arming: BTreeMap::new(),
            warnings: Vec::new(),
            q_probes: HashMap::new(),
            last_gcs_heartbeat: None,
            telemetry: TelemetryAggregator::new(),
            messages: MessageLog::new(WallClock::now_system()),
            runs: BTreeMap::new(),
            next_run: 1,
            transfers: BTreeMap::new(),
            param_runs: BTreeMap::new(),
            param_writes: BTreeMap::new(),
            menu_runs: BTreeMap::new(),
            log_runs: BTreeMap::new(),
            log_stops: BTreeMap::new(),
            file_runs: BTreeMap::new(),
            last_file_seq: BTreeMap::new(),
            next_menu_id: 1,
            param_lists: BTreeMap::new(),
            param_revisions: BTreeMap::new(),
            next_ftp_session: 1,
            actions: Vec::new(),
        }
    }

    /// True when no link or output exists (the session has ended).
    pub fn is_idle(&self) -> bool {
        self.links.is_empty() && self.outputs.is_empty()
    }

    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Action> {
        match input {
            Input::OpenLink { id, request } => self.open_link(id, request),
            Input::AddOutput { id, config } => self.add_output(id, config),
            Input::Close { id } => self.close(id),
            Input::Opened { id } => self.opened(id),
            Input::Failed { id, error } => self.failed(id, error, now),
            Input::Received {
                id,
                bytes,
                crc_errors,
                frames,
            } => self.received(id, bytes, crc_errors, frames, now),
            Input::SetGcsSystemId(system_id) => self.config.gcs_system_id = system_id,
            Input::VehicleAction {
                request_id,
                system_id,
                action,
            } => self.start_action(request_id, system_id, action, now),
            Input::StopMotorTests => self.stop_motor_tests(now),
            Input::Mission {
                request_id,
                system_id,
                op,
            } => self.start_mission(request_id, system_id, op, now),
            Input::CancelMission { system_id } => self.cancel_mission(system_id, now),
            Input::PageStreams {
                system_id,
                group,
                enabled,
            } => self.set_page_streams(system_id, group, enabled, now),
            Input::Params {
                request_id,
                system_id,
                op,
            } => self.start_params(request_id, system_id, op, now),
            Input::ParamSet {
                request_id,
                system_id,
                name,
                value,
                held,
            } => self.start_param_set((request_id, system_id), &name, value, held, now),
            Input::OsdMenu {
                request_id,
                system_id,
                screen,
                op,
            } => self.start_osd_menu(request_id, system_id, screen, op, now),
            Input::Logs {
                request_id,
                system_id,
                op,
            } => self.start_logs(request_id, system_id, op, now),
            Input::Files {
                request_id,
                system_id,
                op,
            } => self.start_files(request_id, system_id, op, now),
            Input::CancelFiles { system_id } => self.stop_files(system_id, FileError::Cancelled, now),
            Input::FileStorageFailed { request_id, message } => {
                let run = self.file_runs.iter().find(|(_, r)| r.request_id == request_id);
                if let Some(system_id) = run.map(|(sys, _)| *sys) {
                    self.stop_files(system_id, FileError::Disk { message }, now);
                }
            }
            Input::CancelLogs { system_id } => self.stop_logs(system_id, LogError::Cancelled, now),
            Input::LogStorageFailed { request_id, message } => {
                let run = self.log_runs.iter().find(|(_, r)| r.request_id == request_id);
                if let Some(system_id) = run.map(|(id, _)| *id) {
                    self.stop_logs(system_id, LogError::Disk { message }, now);
                }
            }
            Input::Tick => self.tick(now),
        }
        std::mem::take(&mut self.actions)
    }

    // ---- user requests -------------------------------------------------

    fn open_link(&mut self, id: LinkId, request: LinkRequest) {
        let mut sm = LinkStateMachine::new(self.config.heartbeat_timeout);
        if matches!(request.config, LinkConfig::Serial { .. }) {
            sm.retry_like_serial();
        }
        // A replay that reached its end should stay finished.
        sm.open(!matches!(request.config, LinkConfig::Replay { .. }));
        let name = request
            .name
            .clone()
            .unwrap_or_else(|| default_link_name(&request.config));
        self.actions.push(Action::Open {
            id,
            config: request.config.clone(),
        });
        self.links.insert(
            id,
            LinkEntry {
                request,
                name,
                sm,
                stats: LinkStatsTracker::new(),
                tx_sequence: 0,
                error: None,
            },
        );
    }

    fn add_output(&mut self, id: LinkId, config: OutputConfig) {
        let OutputConfig::UdpSend { host, port } = &config;
        self.actions.push(Action::Open {
            id,
            config: LinkConfig::UdpConnect {
                host: host.clone(),
                port: *port,
            },
        });
        self.outputs.insert(
            id,
            OutputEntry {
                config,
                open: false,
                error: None,
                tx_frames: 0,
                rx_frames: 0,
            },
        );
    }

    fn close(&mut self, id: LinkId) {
        if self.links.remove(&id).is_some() {
            self.registry.remove_link(id);
            self.forget_commands(id);
            self.streams.forget_link(id);
            self.warnings.retain(|w| match w {
                GcsWarning::DuplicateGcsSystemId { link, .. }
                | GcsWarning::StreamRatesFallback { link, .. } => *link != id,
            });
            self.q_probes.retain(|sys, _| self.registry.get(*sys).is_some());
            self.calibrations
                .retain(|sys, _| self.registry.get(*sys).is_some());
            self.calibration_streams
                .retain(|sys| self.registry.get(*sys).is_some());
            self.reboots.retain(|sys, _| self.registry.get(*sys).is_some());
            // Out of sight, a vehicle can be flashed or set up by another
            // program, and nothing tells when it comes back: its parameters
            // are read again then.
            self.param_lists.retain(|sys, store| {
                let known = self.registry.get(*sys).is_some();
                if !known {
                    self.param_revisions.insert(*sys, store.list.revision);
                }
                known
            });
        }
        self.outputs.remove(&id);
        self.actions.push(Action::Close { id });
    }

    // ---- transport events ----------------------------------------------

    fn opened(&mut self, id: LinkId) {
        if let Some(link) = self.links.get_mut(&id) {
            link.sm.opened();
            link.error = None;
        } else if let Some(out) = self.outputs.get_mut(&id) {
            out.open = true;
            out.error = None;
        }
    }

    fn failed(&mut self, id: LinkId, error: String, now: Instant) {
        if let Some(link) = self.links.get_mut(&id) {
            // A serial port that is unplugged fails every second.
            if link.error.as_ref() != Some(&error) {
                tracing::warn!(link = id, %error, "link failed");
            }
            link.sm.failed(now);
            link.error = Some(error);
            self.forget_commands(id);
            self.streams.forget_link(id);
        } else if let Some(out) = self.outputs.get_mut(&id) {
            tracing::warn!(output = id, %error, "output failed");
            out.open = false;
            out.error = Some(error);
        }
    }

    fn received(&mut self, id: LinkId, bytes: usize, crc_errors: u64, frames: Vec<RawFrame>, now: Instant) {
        if let Some(inspector) = &mut self.inspector {
            for frame in &frames {
                inspector.add(MessageDirection::Received, id, frame, now);
            }
        }
        if let Some(out) = self.outputs.get_mut(&id) {
            out.rx_frames += frames.len() as u64;
            for frame in frames {
                self.route_from_output(frame, now);
            }
            return;
        }
        let Some(link) = self.links.get_mut(&id) else {
            return;
        };
        link.stats.on_rx_bytes(bytes, now);
        link.stats.on_crc_errors(crc_errors);
        for frame in frames {
            self.on_vehicle_frame(id, frame, now);
        }
    }

    fn on_vehicle_frame(&mut self, id: LinkId, frame: RawFrame, now: Instant) {
        let Some(link) = self.links.get_mut(&id) else {
            return;
        };
        let replay = matches!(link.request.config, LinkConfig::Replay { .. });
        // System 0 means "everyone" as a target and is nobody's own id, so
        // this is damaged data whose checksum fits by chance (seen over ELRS
        // as a heartbeat). Recorded for a later look, used for nothing.
        if frame.system_id() == BROADCAST_SYSTEM_ID {
            tracing::warn!(link = id, "dropped a message from system 0");
            if !replay {
                self.actions.push(Action::Record { frame });
            }
            return;
        }
        link.stats.on_frame(&frame, now);
        let message = decode(&frame).ok();
        let (system_id, component_id) = (frame.system_id(), frame.component_id());

        // Per-link facts are taken from every copy, duplicates included:
        // a heartbeat keeps *this* link alive even if another link was faster.
        match &message {
            Some(MavMessage::HEARTBEAT(hb)) => self.on_heartbeat(id, system_id, component_id, hb, now),
            Some(MavMessage::RADIO_STATUS(status)) => link.stats.on_radio_status(status.clone(), now),
            _ => {}
        }
        let from_autopilot = self
            .registry
            .get(system_id)
            .is_some_and(|v| v.component_id == component_id);
        if from_autopilot && let Some(message) = &message {
            self.streams.on_message(id, system_id, message.message_id(), now);
        }

        if self.dedup.is_duplicate(id, &frame, now) {
            return;
        }
        let first_action = self.actions.len();
        self.forward_to_outputs(&frame);

        if let Some(message) = &message {
            if from_autopilot {
                self.telemetry.on_message(system_id, message, now);
                if let Some(hold) = self.motor_holds.get_mut(&system_id) {
                    hold.on_heard(now);
                }
            }
            if let MavMessage::HEARTBEAT(_) = message {
                self.clear_stale_guided_target(system_id);
                if from_autopilot {
                    self.motor_hold_heartbeat(system_id, now);
                }
            }
        }

        match message {
            Some(MavMessage::STATUSTEXT(text)) => {
                if from_autopilot {
                    let text = text.text.to_str().unwrap_or_default();
                    self.motor_hold_text(system_id, text, now);
                    self.on_log_message(system_id, component_id, now, |job| job.on_text(text));
                    if let Some(calibration) = self.calibrations.get_mut(&system_id) {
                        calibration.on_text(text, now);
                    }
                }
                let boot_ms = self.telemetry.boot_ms(system_id);
                self.messages.catch_up(WallClock::now_system());
                if let Some(m) = self
                    .messages
                    .on_statustext(system_id, component_id, &text, boot_ms, now)
                {
                    self.actions.push(Action::Message(m));
                }
            }
            Some(MavMessage::COMMAND_ACK(ack)) => self.on_command_ack(id, system_id, &ack, now),
            Some(MavMessage::COMMAND_LONG(m))
                if from_autopilot && m.command == MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS =>
            {
                self.calibration(system_id).on_accel_position(m.param1, now);
            }
            Some(MavMessage::MAG_CAL_PROGRESS(m)) if from_autopilot => {
                self.calibration(system_id).on_mag_cal_progress(&m, now);
                self.keep_calibration_streams(system_id, now);
            }
            Some(MavMessage::MAG_CAL_REPORT(m)) if from_autopilot => {
                self.calibration(system_id).on_mag_cal_report(&m, now);
                self.keep_calibration_streams(system_id, now);
            }
            // Older firmware may still ask with MISSION_REQUEST.
            #[allow(deprecated)]
            Some(
                ref m @ (MavMessage::MISSION_REQUEST_INT(_)
                | MavMessage::MISSION_REQUEST(_)
                | MavMessage::MISSION_ACK(_)
                | MavMessage::MISSION_COUNT(_)
                | MavMessage::MISSION_ITEM_INT(_)),
            ) => self.on_mission_message(system_id, component_id, m, now),
            Some(MavMessage::SYSTEM_TIME(time)) => {
                if let Some(RegistryEvent::Rebooted { system_id }) =
                    self.registry
                        .on_system_time(id, system_id, component_id, time.time_boot_ms, now)
                {
                    tracing::info!(system_id, "vehicle rebooted; requesting telemetry again");
                    self.on_restarted(system_id, now);
                    // Behind a radio another board may answer with this
                    // system ID now: ask again which one it is.
                    self.registry.forget_unique_id(system_id);
                    self.request_autopilot_version(system_id, now);
                }
            }
            Some(MavMessage::PARAM_VALUE(value)) => self.on_param_value(system_id, component_id, &value, now),
            Some(MavMessage::PARAM_ERROR(error)) => self.on_param_error(system_id, component_id, &error, now),
            Some(MavMessage::OSD_PARAM_SHOW_CONFIG_REPLY(reply)) => {
                self.on_menu_reply(system_id, component_id, now, |menu| menu.on_shown(&reply, now));
            }
            Some(MavMessage::OSD_PARAM_CONFIG_REPLY(reply)) => {
                self.on_menu_reply(system_id, component_id, now, |menu| menu.on_written(&reply, now));
            }
            Some(MavMessage::LOG_ENTRY(entry)) => {
                self.on_log_message(system_id, component_id, now, |job| job.on_entry(&entry, now));
            }
            Some(MavMessage::LOG_DATA(data)) => {
                self.stop_logs_again(id, system_id, component_id, &data, now);
                self.on_log_message(system_id, component_id, now, |job| job.on_data(&data, now));
            }
            Some(MavMessage::FILE_TRANSFER_PROTOCOL(data)) => {
                self.on_ftp(system_id, component_id, &data, now)
            }
            // A camera or a companion computer may have the vehicle's system ID.
            Some(MavMessage::AUTOPILOT_VERSION(version)) if from_autopilot => {
                self.on_autopilot_version(system_id, &version, now);
            }
            _ => {}
        }

        // A replayed log is already recorded; don't copy it into a new one.
        // Data of a downloaded log or file goes into its own file, so it is
        // not recorded twice. Only the job knows which packets it keeps: the
        // vehicle may be sending others to another ground station.
        let kept = self.actions[first_action..]
            .iter()
            .any(|a| matches!(a, Action::LogData { .. } | Action::FileData { .. }));
        if !replay && !kept {
            // Before what this frame led to, so the log stays in order.
            self.actions.insert(first_action, Action::Record { frame });
        }
    }

    fn on_heartbeat(
        &mut self,
        id: LinkId,
        system_id: u8,
        component_id: u8,
        hb: &HEARTBEAT_DATA,
        now: Instant,
    ) {
        let (keeps_alive, event) = self.registry.on_heartbeat(id, system_id, component_id, hb, now);
        match event {
            Some(RegistryEvent::NewVehicle { system_id }) => self.on_new_vehicle(system_id, now),
            // Behind a radio it may be another board, on for longer than the
            // first one, so that its clock tells of no reboot.
            Some(RegistryEvent::HeardAgain { system_id }) => self.request_autopilot_version(system_id, now),
            Some(RegistryEvent::GcsHeartbeat { system_id }) if system_id == self.config.gcs_system_id => {
                self.warn(GcsWarning::DuplicateGcsSystemId { link: id, system_id });
            }
            _ => {}
        }
        if keeps_alive {
            let became_connected = self
                .links
                .get_mut(&id)
                .is_some_and(|l| l.sm.heartbeat(now) == Transition::BecameConnected);
            if became_connected {
                tracing::info!(link = id, system_id, "link connected");
            }
            // The rates belong to a vehicle on a link: a second vehicle heard
            // on a link that is already connected has to be asked too.
            if became_connected || !self.streams.expects(id, system_id) {
                self.start_streams(id, system_id, now);
            }
        }
        if self
            .registry
            .get(system_id)
            .is_some_and(|v| v.component_id == component_id)
        {
            let armed = hb.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
            self.check_disarmed(id, system_id, armed, now);
        }
    }

    /// A heartbeat from the autopilot decides about a setting that waits for
    /// it (ADR 0028). Only on the link the write goes to: a heartbeat on
    /// another one may have been on its way since before the request.
    fn check_disarmed(&mut self, link: LinkId, system_id: u8, armed: bool, now: Instant) {
        if let Some(r) = self.param_writes.get_mut(&system_id)
            && r.link == link
            && let Some(check) = r.check.take()
        {
            match check.on_heartbeat(armed) {
                Some(message) => {
                    r.write.sent_late(now);
                    self.send(link, &message, now);
                }
                None => {
                    tracing::warn!(
                        system_id,
                        name = r.write.name(),
                        "armed: not written without the hold"
                    );
                    let step = if r.write.is_first_try() {
                        WriteStep {
                            send: Vec::new(),
                            done: Some(Err(ParamError::Armed)),
                        }
                    } else {
                        r.write.stop_sending(ParamError::Armed, now)
                    };
                    self.apply_write_step(system_id, step, now);
                }
            }
        }
        if let Some(r) = self.menu_runs.get_mut(&system_id)
            && r.link == link
            && let Some(check) = r.check.take()
        {
            match check.on_heartbeat(armed) {
                Some(message) => {
                    r.menu.sent_late(now);
                    self.send(link, &message, now);
                }
                None => {
                    tracing::warn!(system_id, "armed: OSD menu line not written without the hold");
                    let step = MenuStep {
                        send: None,
                        done: Some(Err(OsdMenuError::Armed)),
                    };
                    self.apply_menu_step(system_id, step, now);
                }
            }
        }
    }

    /// Asks for a heartbeat now instead of within a second. Nobody waits for
    /// the acknowledgement: the regular heartbeat does the same.
    fn request_heartbeat(&mut self, link: LinkId, (system_id, component_id): (u8, u8), now: Instant) {
        let params = [HEARTBEAT_DATA::ID as f32, 0., 0., 0., 0., 0., 0.];
        let command = MavCmd::MAV_CMD_REQUEST_MESSAGE;
        let message = CommandMessage::long(system_id, component_id, command, params);
        self.send(link, &message.into_message(), now);
    }

    fn on_new_vehicle(&mut self, system_id: u8, now: Instant) {
        let Some(vehicle) = self.registry.get(system_id) else {
            return;
        };
        tracing::info!(system_id, class = ?vehicle.class(), "new vehicle");
        if vehicle.mav_type == MavType::MAV_TYPE_FIXED_WING as u32 {
            // Plain QuadPlanes heartbeat as fixed wing: ask for Q_ENABLE.
            self.q_probes.insert(
                system_id,
                ParamProbe {
                    attempts: 0,
                    next_at: now,
                },
            );
        }
        self.request_autopilot_version(system_id, now);
    }

    fn request_autopilot_version(&mut self, system_id: u8, now: Instant) {
        let params = [AUTOPILOT_VERSION_ID, 0., 0., 0., 0., 0., 0.];
        self.submit_command(
            system_id,
            MavCmd::MAV_CMD_REQUEST_MESSAGE,
            params,
            CommandPurpose::AutopilotVersion { system_id },
            now,
        );
    }

    fn on_param_value(&mut self, system_id: u8, component_id: u8, value: &PARAM_VALUE_DATA, now: Instant) {
        if value.param_id.to_str().is_ok_and(|name| name == Q_ENABLE) {
            self.registry.set_q_enable(system_id, value.param_value > 0.5);
            self.q_probes.remove(&system_id);
        }
        let from_autopilot = self
            .registry
            .get(system_id)
            .is_some_and(|v| v.component_id == component_id);
        if !from_autopilot {
            return;
        }
        if let Some(store) = self.param_lists.get_mut(&system_id)
            && store.update(value)
        {
            tracing::debug!(system_id, name = %params::param_name(value), "parameter changed");
        }
        if let Some(r) = self.param_runs.get_mut(&system_id) {
            let outcome = r.download.on_param_value(value, now);
            self.apply_param_outcome(system_id, outcome, now);
        }
        self.on_log_message(system_id, component_id, now, |job| {
            job.on_param(
                value.param_id.to_str().unwrap_or_default(),
                value.param_value,
                now,
            )
        });
        // Before the first `PARAM_SET` went out, a value is no answer to it.
        if let Some(r) = self.param_writes.get_mut(&system_id)
            && !(r.check.is_some() && r.write.is_first_try())
        {
            let step = r.write.on_param_value(value);
            self.apply_write_step(system_id, step, now);
        }
    }

    /// A `PARAM_ERROR` from the autopilot, addressed to us.
    fn on_param_error(&mut self, system_id: u8, component_id: u8, error: &PARAM_ERROR_DATA, now: Instant) {
        let Some(r) = self.param_writes.get_mut(&system_id) else {
            return;
        };
        if component_id != r.component_id || error.target_system != self.config.gcs_system_id {
            return;
        }
        let step = r.write.on_param_error(error);
        self.apply_write_step(system_id, step, now);
    }

    /// An FTP reply. Only replies from the autopilot addressed to us belong
    /// to our requests.
    fn on_ftp(&mut self, system_id: u8, component_id: u8, data: &FILE_TRANSFER_PROTOCOL_DATA, now: Instant) {
        if data.target_system != self.config.gcs_system_id {
            return;
        }
        let packet = Packet::decode(&data.payload);
        if packet.session == file_transfer::SESSION {
            // Before the answer makes the job ask for the next thing.
            self.stop_files_when_armed(system_id, now);
            if let Some(r) = self.file_runs.get_mut(&system_id)
                && r.component_id == component_id
            {
                let step = r.job.on_packet(&packet, now);
                self.apply_file_step(system_id, step, now);
            }
            return;
        }
        let Some(r) = self.param_runs.get_mut(&system_id) else {
            return;
        };
        if component_id != r.component_id {
            return;
        }
        let outcome = r.download.on_ftp(data, now);
        self.apply_param_outcome(system_id, outcome, now);
    }

    /// Nothing that ran on the vehicle goes on, and its stream rates are lost.
    fn on_restarted(&mut self, system_id: u8, now: Instant) {
        *self.reboots.entry(system_id).or_default() += 1;
        // A reboot ends any calibration and disarms.
        self.calibrations.remove(&system_id);
        self.calibration_streams.remove(&system_id);
        // It ends a motor test too, but one that is still held
        // now began after the reboot, which is noticed late: a
        // vehicle that restarts is silent for longer than
        // `motor_hold::SILENCE`. So it needs its stop (ADR 0023),
        // and `motor_crossings` stays: it lapses by itself.
        self.stop_motor_hold(system_id, now);
        self.arming.remove(&system_id);
        self.telemetry.forget_ekf(system_id);
        self.restart_streams(system_id, now);
    }

    fn on_autopilot_version(&mut self, system_id: u8, version: &AUTOPILOT_VERSION_DATA, now: Instant) {
        if self.registry.set_autopilot_version(system_id, version) {
            tracing::info!(system_id, "another board answers with this system ID");
            self.on_restarted(system_id, now);
        }
    }

    // ---- commands and streams --------------------------------------------

    /// Sends a command on the vehicle's command link (one link only).
    fn submit_command(
        &mut self,
        system_id: u8,
        command: MavCmd,
        params: [f32; 7],
        purpose: CommandPurpose,
        now: Instant,
    ) {
        let Some(vehicle) = self.registry.get(system_id) else {
            return;
        };
        let (Some(link), component_id) = (vehicle.command_link(now), vehicle.component_id) else {
            return;
        };
        self.submit_command_on(link, system_id, component_id, command, params, purpose, now);
    }

    #[allow(clippy::too_many_arguments)]
    fn submit_command_on(
        &mut self,
        link: LinkId,
        system_id: u8,
        component_id: u8,
        command: MavCmd,
        params: [f32; 7],
        purpose: CommandPurpose,
        now: Instant,
    ) {
        if self.is_replay(link) {
            return; // a log cannot answer
        }
        let message = CommandMessage::long(system_id, component_id, command, params);
        let message = self.commands.submit(link, message, purpose, now);
        self.send(link, &message.into_message(), now);
    }

    fn on_command_ack(&mut self, link: LinkId, system_id: u8, ack: &COMMAND_ACK_DATA, now: Instant) {
        if let Some(outcome) = self.commands.on_ack(link, system_id, ack, now) {
            self.on_command_outcome(outcome, now);
        } else if ack.command == MavCmd::MAV_CMD_DO_MOTOR_TEST
            && !matches!(
                ack.result,
                MavResult::MAV_RESULT_ACCEPTED | MavResult::MAV_RESULT_IN_PROGRESS
            )
            && self.motor_holds.remove(&system_id).is_some()
        {
            tracing::warn!(system_id, result = ?ack.result, "motor hold: keep-alive refused");
        }
    }

    fn on_command_outcome(&mut self, outcome: CommandOutcome, now: Instant) {
        let (purpose, result) = match outcome {
            CommandOutcome::Acked(purpose, result) => (purpose, Some(result)),
            CommandOutcome::TimedOut(purpose) => (purpose, None),
        };
        match purpose {
            CommandPurpose::StreamInterval {
                link,
                system_id,
                message_id,
            } => {
                let rate_result = match result {
                    Some(MavResult::MAV_RESULT_ACCEPTED) => RateResult::Accepted,
                    Some(MavResult::MAV_RESULT_UNSUPPORTED) => RateResult::Unsupported,
                    Some(_) => RateResult::Refused,
                    None => RateResult::TimedOut,
                };
                if rate_result == RateResult::Accepted {
                    let outdated = GcsWarning::StreamRatesFallback { link, system_id };
                    self.warnings.retain(|w| *w != outdated);
                }
                if let Some(step) = self.streams.on_result(link, system_id, message_id, rate_result) {
                    self.apply_stream_step(link, system_id, step, now);
                }
            }
            CommandPurpose::AutopilotVersion { system_id } => {
                if result != Some(MavResult::MAV_RESULT_ACCEPTED) {
                    // Older firmware: the legacy request.
                    self.submit_command(
                        system_id,
                        legacy_capabilities_command(),
                        [1., 0., 0., 0., 0., 0., 0.],
                        CommandPurpose::AutopilotCapabilities { system_id },
                        now,
                    );
                }
            }
            CommandPurpose::AutopilotCapabilities { .. } => {}
            CommandPurpose::Action { run } => self.on_step_result(run, result, now),
        }
    }

    // ---- pilot actions ---------------------------------------------------

    fn start_action(&mut self, request_id: u64, system_id: u8, action: VehicleAction, now: Instant) {
        let unavailable = |reason| ActionResult::Unavailable { reason };
        match action {
            VehicleAction::MotorTestUpdate {
                motor,
                count,
                throttle_pct,
            } if self.motor_holds.contains_key(&system_id) => {
                let target = HoldTarget {
                    motor,
                    count,
                    throttle_pct,
                };
                let result = self.renew_motor_hold(system_id, target, now);
                return self.action_done(request_id, result);
            }
            VehicleAction::MotorTestStop if self.motor_may_run(system_id, now) => {
                let result = if self.stop_motor(system_id, now) {
                    ActionResult::Accepted
                } else {
                    unavailable(ActionUnavailable::NoLink)
                };
                return self.action_done(request_id, result);
            }
            VehicleAction::MotorTestHold { .. } => {}
            // The stop is what stops the motor: during a motor test the
            // vehicle takes itself for disarmed (`AP_Arming::is_armed`), so
            // it accepts a disarm, forced or not, and does nothing.
            VehicleAction::Disarm | VehicleAction::EmergencyStop => {
                if self.motor_may_run(system_id, now) {
                    self.stop_motor(system_id, now);
                }
            }
            // Any other action stops a hold first.
            _ => self.stop_motor_hold(system_id, now),
        }
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.action_done(request_id, unavailable(ActionUnavailable::NoVehicle));
        };
        let link = match action {
            VehicleAction::RebootToBootloader { link } => {
                vehicle.live_links(now).contains(&link).then_some(link)
            }
            // The vehicle's armed state is from the link that heard it last. If
            // that is a replay, a test must not start on another link (below).
            VehicleAction::MotorTestHold { .. }
                if vehicle.command_link(now).is_some_and(|l| self.is_replay(l)) =>
            {
                vehicle.command_link(now)
            }
            // A link that just failed counts as live for a while; these must
            // not wait for it.
            VehicleAction::Disarm | VehicleAction::EmergencyStop | VehicleAction::MotorTestHold { .. } => {
                vehicle
                    .live_links(now)
                    .into_iter()
                    .find(|&link| self.can_send(link))
                    .or_else(|| vehicle.command_link(now))
            }
            _ => vehicle.command_link(now),
        };
        let Some(link) = link else {
            return self.action_done(request_id, unavailable(ActionUnavailable::NoLink));
        };
        if self.is_replay(link) {
            return self.action_done(request_id, unavailable(ActionUnavailable::Replay));
        }
        let calibration = self.calibrations.get(&system_id);
        let view = VehicleView {
            class: vehicle.class(),
            armed: vehicle.armed(),
            custom_mode: vehicle.custom_mode,
            position: self.telemetry.position(system_id),
            guided_target: self.telemetry.guided_target(system_id),
            motor_test_running: self.motor_holds.contains_key(&system_id),
            arming: self.arming.get(&system_id).is_some_and(|&until| now < until),
            calibrating: calibration.is_some_and(|c| c.busy(now))
                || self.in_flight(system_id, actions::starts_calibration),
            calibration_answer_due: self.in_flight(system_id, actions::steers_calibration),
            accel_pose: calibration.and_then(Calibration::waiting_pose),
            compass_save: calibration.and_then(|c| c.compass_save(now)),
        };
        let component_id = vehicle.component_id;
        let steps = match actions::plan(action, &view) {
            Ok(steps) => steps,
            Err(reason) => return self.action_done(request_id, unavailable(reason)),
        };
        match action {
            VehicleAction::MotorTestHold {
                motor,
                count,
                throttle_pct,
            } => {
                let target = HoldTarget {
                    motor,
                    count,
                    throttle_pct,
                };
                self.motor_crossings.remove(&system_id);
                self.motor_spun.insert(system_id, now);
                self.motor_hold_runs.insert(system_id, self.next_run);
                self.motor_holds.insert(system_id, MotorHold::start(target, now));
            }
            // Armed for the motor test from the moment the command goes
            // out: every attempt, then the heartbeat grace.
            VehicleAction::Arm | VehicleAction::ForceArm => {
                let attempts = ACK_TIMEOUT * u32::from(MAX_ATTEMPTS);
                self.arming
                    .insert(system_id, now + attempts + actions::ARM_HEARTBEAT_GRACE);
            }
            VehicleAction::StartAccelCalibration => self.calibration(system_id).accel_start(now),
            _ => {}
        }
        tracing::info!(
            request_id,
            system_id,
            ?action,
            steps = steps.len(),
            "pilot action"
        );
        let run = self.next_run;
        self.next_run += 1;
        self.runs.insert(
            run,
            ActionRun {
                request_id,
                system_id,
                component_id,
                link,
                action,
                view,
                steps: steps.into(),
                current: None,
            },
        );
        self.send_next_step(run, now);
    }

    fn send_next_step(&mut self, run: u64, now: Instant) {
        let Some(r) = self.runs.get_mut(&run) else { return };
        let Some(step) = r.steps.pop_front() else {
            let r = self.runs.remove(&run);
            if let Some(r) = r {
                match r.action {
                    VehicleAction::Arm | VehicleAction::ForceArm => {
                        self.arming
                            .insert(r.system_id, now + actions::ARM_HEARTBEAT_GRACE);
                    }
                    VehicleAction::Disarm | VehicleAction::EmergencyStop => {
                        self.arming.remove(&r.system_id);
                    }
                    _ => {}
                }
                let target = actions::resulting_target(r.action, &r.view);
                self.telemetry.set_guided_target(r.system_id, target);
                self.action_done(r.request_id, ActionResult::Accepted);
            }
            return;
        };
        r.current = Some(step.command());
        let message = command_message(r.system_id, r.component_id, step);
        let link = r.link;
        let purpose = CommandPurpose::Action { run };
        let message = match actions::once_timeout(r.action) {
            Some(timeout) => self.commands.submit_once(link, message, purpose, timeout, now),
            None => self.commands.submit(link, message, purpose, now),
        };
        self.send(link, &message.into_message(), now);
    }

    fn on_step_result(&mut self, run: u64, result: Option<MavResult>, now: Instant) {
        let Some((system_id, action, command)) = self
            .runs
            .get(&run)
            .and_then(|r| Some((r.system_id, r.action, r.current?)))
        else {
            return;
        };
        if result == Some(MavResult::MAV_RESULT_ACCEPTED) {
            self.calibration_step_accepted(system_id, action, command, now);
        }
        let command = command_name(command);
        let outcome = match result {
            Some(MavResult::MAV_RESULT_ACCEPTED) => return self.send_next_step(run, now),
            Some(result) => ActionResult::Rejected {
                command,
                result: rejection(result),
            },
            None => ActionResult::TimedOut { command },
        };
        if let Some(r) = self.runs.remove(&run) {
            match r.action {
                // Refused: nothing runs. Unanswered: if it did start, it
                // ends on its timeout once the keep-alives stop.
                VehicleAction::MotorTestHold { .. }
                    if self.motor_hold_runs.get(&r.system_id) == Some(&run) =>
                {
                    self.motor_holds.remove(&r.system_id);
                }
                // Refused: not armed. Unanswered: it may be.
                VehicleAction::Arm | VehicleAction::ForceArm
                    if matches!(outcome, ActionResult::Rejected { .. }) =>
                {
                    self.arming.remove(&r.system_id);
                }
                VehicleAction::StartAccelCalibration => self.calibration(system_id).accel_not_started(),
                _ => {}
            }
            tracing::warn!(request_id = r.request_id, ?outcome, "pilot action failed");
            self.action_done(r.request_id, outcome);
        }
    }

    // ---- calibration (ADR 0012) ------------------------------------------

    /// Whether such an action still waits for this vehicle's answer.
    fn in_flight(&self, system_id: u8, kind: fn(VehicleAction) -> bool) -> bool {
        self.runs
            .values()
            .any(|r| r.system_id == system_id && kind(r.action))
    }

    fn calibration(&mut self, system_id: u8) -> &mut Calibration {
        self.calibrations.entry(system_id).or_default()
    }

    /// Follows the calibration commands the vehicle accepted. Per command,
    /// not per action: a save is done once its first step is.
    fn calibration_step_accepted(
        &mut self,
        system_id: u8,
        action: VehicleAction,
        command: MavCmd,
        now: Instant,
    ) {
        let calibration = self.calibration(system_id);
        match (action, command) {
            (VehicleAction::StartAccelCalibration, _) => calibration.accel_accepted(now),
            (VehicleAction::ConfirmAccelPose { pose }, _) => calibration.accel_pose_accepted(pose, now),
            (VehicleAction::StartCompassCalibration, _) => calibration.compass_started(now),
            (_, MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL) => calibration.compass_saved(now),
            (VehicleAction::CancelCompassCalibration, _) => calibration.compass_cancelled(now),
            _ => return,
        }
        self.keep_calibration_streams(system_id, now);
    }

    /// Keeps the calibration messages coming until a compass calibration is
    /// saved or dropped, also when the pilot leaves the page.
    fn keep_calibration_streams(&mut self, system_id: u8, now: Instant) {
        let needed = self
            .calibrations
            .get(&system_id)
            .is_some_and(Calibration::compass_unfinished);
        let changed = if needed {
            self.calibration_streams.insert(system_id)
        } else {
            self.calibration_streams.remove(&system_id)
        };
        let group = StreamGroup::Calibration;
        if changed && !self.page_streams.contains(&(system_id, group)) {
            self.request_group(system_id, group, needed, now);
        }
    }

    // ---- held motor test (ADR 0010) --------------------------------------

    /// The links a motor test command can really go out on, the one that heard
    /// the vehicle last first: [`crate::vehicles::Vehicle::live_links`] also
    /// has links that just failed.
    fn motor_links(&self, system_id: u8, now: Instant) -> Option<(Vec<LinkId>, u8)> {
        let vehicle = self.registry.get(system_id)?;
        let mut links = vehicle.live_links(now);
        links.retain(|&link| self.can_send(link));
        (!links.is_empty()).then_some((links, vehicle.component_id))
    }

    /// Sends a motor test once, outside the command tracker: a lost
    /// keep-alive is covered by the next one.
    /// Returns `false` when no link to the vehicle is left.
    fn send_motor_test(&mut self, system_id: u8, step: Step, now: Instant) -> bool {
        let Some((links, component_id)) = self.motor_links(system_id, now) else {
            return false;
        };
        let message = command_message(system_id, component_id, step);
        self.send(links[0], &message.into_message(), now);
        self.motor_spun.insert(system_id, now);
        true
    }

    /// Sends the stop once on every link, not only on the best one: a
    /// keep-alive may still wait on a slower link, and would start the motor
    /// again if the stop overtook it. A link keeps the order. A second stop
    /// only starts a test with no time. A lost stop is covered by the timeout.
    /// Returns `false` when no link to the vehicle is left.
    fn send_motor_stop(&mut self, system_id: u8, now: Instant) -> bool {
        let Some((links, component_id)) = self.motor_links(system_id, now) else {
            return false;
        };
        let message =
            command_message(system_id, component_id, actions::motor_test_stop_step()).into_message();
        for link in links {
            self.send(link, &message, now);
        }
        true
    }

    /// Whether a motor may still run by a test of this GCS. The hold can be
    /// gone before the motor stops, when the vehicle went unheard or its
    /// answers were lost.
    fn motor_may_run(&self, system_id: u8, now: Instant) -> bool {
        self.motor_holds.contains_key(&system_id)
            || self
                .motor_spun
                .get(&system_id)
                .is_some_and(|&at| now.saturating_duration_since(at) < motor_hold::MAY_RUN)
    }

    /// The pilot's stop: sent also without a hold, and again when pressed
    /// again. Returns `false` when no link to the vehicle is left.
    fn stop_motor(&mut self, system_id: u8, now: Instant) -> bool {
        self.motor_holds.remove(&system_id);
        tracing::info!(system_id, "motor test: stopped by the pilot");
        self.send_motor_stop(system_id, now)
    }

    /// Stops the motors of every vehicle, held or not. Nothing starts them
    /// again: a later renewal finds no hold.
    fn stop_motor_tests(&mut self, now: Instant) {
        let systems: BTreeSet<u8> = self
            .motor_holds
            .keys()
            .chain(self.motor_spun.keys())
            .copied()
            .filter(|&system_id| self.motor_may_run(system_id, now))
            .collect();
        for system_id in systems {
            self.motor_holds.remove(&system_id);
            tracing::info!(system_id, "motor test: stopped, the app is not in front");
            self.send_motor_stop(system_id, now);
        }
    }

    fn renew_motor_hold(&mut self, system_id: u8, target: HoldTarget, now: Instant) -> ActionResult {
        if !actions::motor_hold_in_range(target) {
            return ActionResult::Unavailable {
                reason: ActionUnavailable::OutOfRange,
            };
        }
        if let Some(hold) = self.motor_holds.get_mut(&system_id) {
            hold.renew(target, now);
            self.tick_motor_hold(system_id, now);
        }
        if self.motor_holds.contains_key(&system_id) {
            ActionResult::Accepted
        } else {
            ActionResult::Unavailable {
                reason: ActionUnavailable::MotorTestEnded,
            }
        }
    }

    fn stop_motor_hold(&mut self, system_id: u8, now: Instant) {
        if self.motor_holds.remove(&system_id).is_some() {
            self.send_motor_stop(system_id, now);
            tracing::info!(system_id, "motor hold: stopped");
        }
    }

    fn tick_motor_hold(&mut self, system_id: u8, now: Instant) {
        let Some(hold) = self.motor_holds.get_mut(&system_id) else {
            return;
        };
        match hold.tick(now) {
            HoldStep::Wait => {}
            HoldStep::Send { motor, throttle_pct } => {
                let step = actions::motor_test_step(motor, throttle_pct);
                if !self.send_motor_test(system_id, step, now) {
                    tracing::warn!(system_id, "motor hold: no link left");
                    self.motor_holds.remove(&system_id);
                }
            }
            HoldStep::Lapsed => {
                tracing::warn!(system_id, "motor hold: the page stopped renewing it");
                self.stop_motor_hold(system_id, now);
            }
            HoldStep::Silent => {
                tracing::warn!(system_id, "motor hold: the vehicle went silent");
                self.motor_holds.remove(&system_id);
            }
            HoldStep::NeverStarted => {
                tracing::warn!(system_id, "motor hold: the vehicle never showed the test");
                self.motor_holds.remove(&system_id);
            }
        }
    }

    fn motor_hold_heartbeat(&mut self, system_id: u8, now: Instant) {
        let armed = self.registry.get(system_id).is_some_and(|v| v.armed());
        if self
            .motor_holds
            .get_mut(&system_id)
            .is_some_and(|hold| hold.on_heartbeat(armed))
        {
            self.vehicle_ended_motor_hold(system_id, now);
        }
    }

    /// The vehicle says when it starts and ends a motor test.
    fn motor_hold_text(&mut self, system_id: u8, text: &str, now: Instant) {
        if text == motor_hold::TEXT_FINISHED {
            self.vehicle_ended_motor_hold(system_id, now);
            return;
        }
        if text != motor_hold::TEXT_STARTING {
            return;
        }
        // The vehicle's end is known, or went unheard while holding on.
        let after_end = self
            .motor_crossings
            .remove(&system_id)
            .is_some_and(|until| now < until);
        let while_held = self
            .motor_holds
            .get(&system_id)
            .is_some_and(|hold| hold.restarted(now));
        if after_end || while_held {
            tracing::warn!(system_id, "motor hold: a keep-alive started it again; stopping");
            self.motor_holds.remove(&system_id);
            self.send_motor_stop(system_id, now);
        }
    }

    fn vehicle_ended_motor_hold(&mut self, system_id: u8, now: Instant) {
        if self.motor_holds.remove(&system_id).is_some() {
            tracing::info!(system_id, "motor hold: ended by the vehicle");
            self.motor_crossings.insert(system_id, now + motor_hold::CROSSING);
        }
    }

    // ---- mission transfers ----------------------------------------------

    fn start_mission(&mut self, request_id: u64, system_id: u8, op: MissionOp, now: Instant) {
        let failed = |error| MissionResult::Failed { error };
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.mission_done(request_id, failed(MissionError::NoVehicle));
        };
        let Some(link) = vehicle.command_link(now) else {
            return self.mission_done(request_id, failed(MissionError::NoLink));
        };
        if self.is_replay(link) {
            return self.mission_done(request_id, failed(MissionError::Replay));
        }
        if self.transfers.contains_key(&system_id) {
            return self.mission_done(request_id, failed(MissionError::Busy));
        }
        let component_id = vehicle.component_id;
        let target = (system_id, component_id);
        let (transfer, first) = match op {
            MissionOp::Download(mission_type) => Transfer::download(target, mission_type, now),
            MissionOp::Upload(mission_type, items) => {
                if let Err(error) = missions::check_items(&items, mission_type) {
                    return self.mission_done(request_id, failed(error));
                }
                Transfer::upload(target, mission_type, items, now)
            }
        };
        tracing::info!(request_id, system_id, progress = ?transfer.progress(), "mission transfer");
        self.transfers.insert(
            system_id,
            MissionRun {
                request_id,
                link,
                component_id,
                transfer,
            },
        );
        self.send(link, &first, now);
    }

    fn cancel_mission(&mut self, system_id: u8, now: Instant) {
        if let Some(r) = self.transfers.get_mut(&system_id) {
            let outcome = r.transfer.cancel();
            self.apply_mission_outcome(system_id, outcome, now);
        }
    }

    /// A mission message from a vehicle. Only messages from its autopilot
    /// and addressed to us belong to our transfer: another ground station
    /// may be transferring with the same vehicle.
    fn on_mission_message(&mut self, system_id: u8, component_id: u8, message: &MavMessage, now: Instant) {
        let Some(r) = self.transfers.get_mut(&system_id) else {
            return;
        };
        let to_us = message
            .target_system_id()
            .is_none_or(|t| t == self.config.gcs_system_id || t == 0);
        if component_id != r.component_id || !to_us {
            return;
        }
        let outcome = r.transfer.on_message(message, now);
        self.apply_mission_outcome(system_id, outcome, now);
    }

    fn apply_mission_outcome(&mut self, system_id: u8, outcome: missions::Outcome, now: Instant) {
        let Some(link) = self.transfers.get(&system_id).map(|r| r.link) else {
            return;
        };
        for message in &outcome.send {
            self.send(link, message, now);
        }
        if let Some(result) = outcome.done
            && let Some(r) = self.transfers.remove(&system_id)
        {
            match &result {
                MissionResult::Done { items, differences } => tracing::info!(
                    system_id,
                    items = items.len(),
                    differences = differences.len(),
                    "mission transfer done"
                ),
                MissionResult::Failed { error } => {
                    tracing::warn!(system_id, ?error, "mission transfer failed")
                }
            }
            self.mission_done(r.request_id, result);
        }
    }

    // ---- parameters --------------------------------------------------------

    fn start_params(&mut self, request_id: u64, system_id: u8, op: ParamOp, now: Instant) {
        let failed = |error| ParamResult::Failed { error };
        if op == ParamOp::Get {
            let result = match self.param_lists.get(&system_id) {
                Some(store) => ParamResult::Done {
                    list: store.list.clone(),
                },
                None => failed(ParamError::NotLoaded),
            };
            return self.params_done(request_id, result);
        }
        // A second download request joins the one running.
        if let Some(r) = self.param_runs.get_mut(&system_id) {
            r.request_ids.push(request_id);
            return;
        }
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.params_done(request_id, failed(ParamError::NoVehicle));
        };
        let Some(link) = vehicle.command_link(now) else {
            return self.params_done(request_id, failed(ParamError::NoLink));
        };
        if self.is_replay(link) {
            return self.params_done(request_id, failed(ParamError::Replay));
        }
        let component_id = vehicle.component_id;
        // Try FTP unless the vehicle said it has none; an unknown answer
        // costs at most a few seconds before the fallback.
        let use_ftp = op == ParamOp::Download && vehicle.supports_ftp() != Some(false);
        let session = self.next_ftp_session;
        self.next_ftp_session = self.next_ftp_session.wrapping_add(1).max(1);
        let (download, first) = Download::start((system_id, component_id), use_ftp, session, now);
        tracing::info!(request_id, system_id, use_ftp, "parameter download");
        self.param_runs.insert(
            system_id,
            ParamRun {
                request_ids: vec![request_id],
                link,
                component_id,
                started: now,
                download,
                written: Vec::new(),
            },
        );
        for message in &first {
            self.send(link, message, now);
        }
    }

    fn apply_param_outcome(&mut self, system_id: u8, outcome: params::Outcome, now: Instant) {
        let Some(link) = self.param_runs.get(&system_id).map(|r| r.link) else {
            return;
        };
        for message in &outcome.send {
            self.send(link, message, now);
        }
        let Some(done) = outcome.done else {
            return;
        };
        let Some(run) = self.param_runs.remove(&system_id) else {
            return;
        };
        let result = match done {
            Ok(downloaded) => {
                let revision = self
                    .param_lists
                    .get(&system_id)
                    .map(|s| s.list.revision)
                    .or_else(|| self.param_revisions.get(&system_id).copied())
                    .map_or(0, |revision| revision.wrapping_add(1));
                let duration_ms = crate::stats::millis(now.duration_since(run.started));
                tracing::info!(
                    system_id,
                    count = downloaded.params.len(),
                    source = ?downloaded.source,
                    duration_ms,
                    "parameters downloaded"
                );
                let list = ParamList {
                    system_id,
                    params: downloaded.params,
                    source: downloaded.source,
                    has_defaults: downloaded.has_defaults,
                    revision,
                    duration_ms,
                };
                self.param_lists.insert(system_id, ParamStore::new(list.clone()));
                ParamResult::Done { list }
            }
            Err(error) => {
                tracing::warn!(system_id, ?error, "parameter download failed");
                ParamResult::Failed { error }
            }
        };
        for request_id in run.request_ids {
            self.params_done(request_id, result.clone());
        }
        self.read_params_again(link, (system_id, run.component_id), run.written, now);
    }

    fn start_param_set(
        &mut self,
        (request_id, system_id): (u64, u8),
        name: &str,
        value: f64,
        held: bool,
        now: Instant,
    ) {
        let failed = |error| ParamSetResult::Failed { error };
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.param_set_done(request_id, failed(ParamError::NoVehicle));
        };
        let Some(link) = vehicle.command_link(now) else {
            return self.param_set_done(request_id, failed(ParamError::NoLink));
        };
        if self.is_replay(link) {
            return self.param_set_done(request_id, failed(ParamError::Replay));
        }
        if self.param_writes.contains_key(&system_id)
            || self.param_runs.contains_key(&system_id)
            || self.menu_runs.get(&system_id).is_some_and(|r| r.menu.is_write())
        {
            return self.param_set_done(request_id, failed(ParamError::Busy));
        }
        // The type comes from the downloaded list; a name not in it is not
        // sent at all.
        let Some(store) = self.param_lists.get(&system_id) else {
            return self.param_set_done(request_id, failed(ParamError::NotLoaded));
        };
        let Some(current) = store.get(name) else {
            return self.param_set_done(request_id, failed(ParamError::UnknownParam));
        };
        if current.value == value {
            let param = current.clone();
            return self.param_set_done(request_id, ParamSetResult::Done { param });
        }
        let component_id = vehicle.component_id;
        match Write::start((system_id, component_id), name, current.param_type, value, now) {
            Err(error) => self.param_set_done(request_id, failed(error)),
            Ok((write, first)) => {
                tracing::info!(request_id, system_id, name, value, "parameter write");
                self.param_writes.insert(
                    system_id,
                    WriteRun {
                        request_id,
                        link,
                        component_id,
                        write,
                        held,
                        check: None,
                    },
                );
                let step = WriteStep {
                    send: vec![first],
                    done: None,
                };
                self.apply_write_step(system_id, step, now);
            }
        }
    }

    fn apply_write_step(&mut self, system_id: u8, step: WriteStep, now: Instant) {
        let Some((link, component_id, held)) = self
            .param_writes
            .get(&system_id)
            .map(|r| (r.link, r.component_id, r.held))
        else {
            return;
        };
        for message in step.send {
            if held || !matches!(message, MavMessage::PARAM_SET(_)) {
                self.send(link, &message, now);
                continue;
            }
            if let Some(r) = self.param_writes.get_mut(&system_id) {
                r.check = Some(DisarmedCheck::new(message, now));
            }
            self.request_heartbeat(link, (system_id, component_id), now);
        }
        let Some(done) = step.done else {
            return;
        };
        let Some(run) = self.param_writes.remove(&system_id) else {
            return;
        };
        let name = run.write.name();
        if let Some(download) = self.param_runs.get_mut(&system_id) {
            download.written.push(name.to_owned());
        }
        let result = match done {
            Ok(_) => match self.param_lists.get(&system_id).and_then(|s| s.get(name)) {
                // The echo already updated the list.
                Some(param) => {
                    tracing::info!(
                        system_id,
                        name,
                        value = param.value,
                        "parameter written and verified"
                    );
                    ParamSetResult::Done { param: param.clone() }
                }
                None => ParamSetResult::Failed {
                    error: ParamError::NotLoaded,
                },
            },
            Err(error) => {
                tracing::warn!(system_id, name, ?error, "parameter write failed");
                ParamSetResult::Failed { error }
            }
        };
        self.param_set_done(run.request_id, result);
    }

    // ---- OSD parameter menus ---------------------------------------------

    fn start_osd_menu(&mut self, request_id: u64, system_id: u8, screen: u8, op: OsdMenuOp, now: Instant) {
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.osd_menu_done(request_id, Err(OsdMenuError::NoVehicle));
        };
        let Some(link) = vehicle.command_link(now) else {
            return self.osd_menu_done(request_id, Err(OsdMenuError::NoLink));
        };
        let component_id = vehicle.component_id;
        if self.is_replay(link) {
            return self.osd_menu_done(request_id, Err(OsdMenuError::Replay));
        }
        // Setting a line saves several parameters: never beside another write.
        // A read changes nothing, so it runs beside them and gives way to the
        // next request (the pilot went to the other menu).
        let writing = self.menu_runs.get(&system_id).is_some_and(|r| r.menu.is_write());
        let blocked = op != OsdMenuOp::Read
            && (self.param_writes.contains_key(&system_id) || self.param_runs.contains_key(&system_id));
        if writing || blocked {
            return self.osd_menu_done(request_id, Err(OsdMenuError::Busy));
        }
        if let Some(read) = self.menu_runs.remove(&system_id) {
            self.next_menu_id = self.next_menu_id.max(read.menu.next_id());
            self.osd_menu_done(read.request_id, Err(OsdMenuError::Busy));
        }
        tracing::info!(request_id, system_id, screen, ?op, "OSD menu request");
        let held = matches!(op, OsdMenuOp::Set { held: true, .. });
        match MenuRequest::start((system_id, component_id), screen, op, self.next_menu_id, now) {
            Err(error) => self.osd_menu_done(request_id, Err(error)),
            Ok((menu, first)) => {
                self.menu_runs.insert(
                    system_id,
                    MenuRun {
                        request_id,
                        link,
                        component_id,
                        menu,
                        held,
                        check: None,
                    },
                );
                let step = MenuStep {
                    send: Some(first),
                    done: None,
                };
                self.apply_menu_step(system_id, step, now);
            }
        }
    }

    // ---- logs ------------------------------------------------------------

    fn start_logs(&mut self, request_id: u64, system_id: u8, op: LogOp, now: Instant) {
        let Some(vehicle) = self.registry.get(system_id) else {
            return self.logs_done(request_id, LogOutcome::Failed(LogError::NoVehicle));
        };
        let Some(link) = vehicle.command_link(now) else {
            return self.logs_done(request_id, LogOutcome::Failed(LogError::NoLink));
        };
        let (component_id, armed) = (vehicle.component_id, vehicle.armed());
        if self.is_replay(link) {
            return self.logs_done(request_id, LogOutcome::Failed(LogError::Replay));
        }
        if armed {
            return self.logs_done(request_id, LogOutcome::Failed(LogError::Armed));
        }
        if self.log_runs.contains_key(&system_id) {
            return self.logs_done(request_id, LogOutcome::Failed(LogError::Busy));
        }
        tracing::info!(request_id, system_id, ?op, "log request");
        match LogJob::start((system_id, component_id), op, now) {
            Err(error) => self.logs_done(request_id, LogOutcome::Failed(error)),
            Ok((job, first)) => {
                self.log_stops.retain(|&(system, _), _| system != system_id);
                self.log_runs.insert(
                    system_id,
                    LogRun {
                        request_id,
                        link,
                        component_id,
                        job,
                    },
                );
                self.send(link, &first, now);
            }
        }
    }

    fn on_log_message(
        &mut self,
        system_id: u8,
        component_id: u8,
        now: Instant,
        feed: impl FnOnce(&mut LogJob) -> log_transfer::Step,
    ) {
        if let Some(r) = self.log_runs.get_mut(&system_id)
            && r.component_id == component_id
        {
            let step = feed(&mut r.job);
            self.apply_log_step(system_id, step, now);
        }
    }

    fn apply_log_step(&mut self, system_id: u8, step: log_transfer::Step, now: Instant) {
        let Some((link, request_id)) = self.log_runs.get(&system_id).map(|r| (r.link, r.request_id)) else {
            return;
        };
        for message in &step.send {
            self.send(link, message, now);
        }
        if let Some((offset, bytes)) = step.write {
            self.actions.push(Action::LogData {
                request_id,
                offset,
                bytes,
            });
        }
        if let Some(outcome) = step.done {
            self.finish_logs(system_id, outcome, now);
        }
    }

    /// Data of a download that was stopped still arrives: stop it again.
    fn stop_logs_again(
        &mut self,
        link: LinkId,
        system_id: u8,
        component_id: u8,
        data: &LOG_DATA_DATA,
        now: Instant,
    ) {
        if let Some(stop) = self.log_stops.get_mut(&(system_id, link))
            && stop.on_data(data, now)
        {
            tracing::info!(
                system_id,
                log_id = data.id,
                "log still arrives; stopping it again"
            );
            self.send(link, &log_transfer::end_request((system_id, component_id)), now);
        }
    }

    fn stop_logs(&mut self, system_id: u8, error: LogError, now: Instant) {
        self.finish_logs(system_id, LogOutcome::Failed(error), now);
    }

    fn finish_logs(&mut self, system_id: u8, outcome: LogOutcome, now: Instant) {
        let Some(run) = self.log_runs.remove(&system_id) else {
            return;
        };
        // Another ground station's transfer is not ours to stop.
        if outcome != LogOutcome::Failed(LogError::VehicleBusy) {
            let end = log_transfer::end_request((system_id, run.component_id));
            self.send(run.link, &end, now);
            let complete = matches!(outcome, LogOutcome::Downloaded { .. });
            if let Some(log_id) = run.job.log_id().filter(|_| !complete) {
                self.log_stops
                    .insert((system_id, run.link), LogStop::new(log_id, now));
            }
        }
        self.logs_done(run.request_id, outcome);
    }

    fn logs_done(&mut self, request_id: u64, outcome: LogOutcome) {
        if let LogOutcome::Failed(error) = &outcome {
            tracing::warn!(request_id, ?error, "log request failed");
        }
        self.actions.push(Action::LogsDone { request_id, outcome });
    }

    // ---- files -----------------------------------------------------------

    fn start_files(&mut self, request_id: u64, system_id: u8, op: FileOp, now: Instant) {
        let refuse = |core: &mut Self, error| core.files_done(request_id, FileOutcome::failed(error));
        let Some(vehicle) = self.registry.get(system_id) else {
            return refuse(self, FileError::NoVehicle);
        };
        let Some(link) = vehicle.command_link(now) else {
            return refuse(self, FileError::NoLink);
        };
        let (component_id, armed) = (vehicle.component_id, vehicle.armed());
        let has_ftp = vehicle.supports_ftp() != Some(false);
        let arming = self.arming.get(&system_id).is_some_and(|&until| now < until);
        if self.is_replay(link) {
            return refuse(self, FileError::Replay);
        }
        if !has_ftp {
            return refuse(self, FileError::NoFtp);
        }
        if (armed || arming) && !op.allowed_while_armed() {
            return refuse(self, FileError::Armed);
        }
        if self.file_runs.contains_key(&system_id) {
            return refuse(self, FileError::Busy);
        }
        tracing::info!(request_id, system_id, op = op.describe(), "file request");
        let last_seq = self.last_file_seq.get(&system_id).copied();
        match FileJob::start(op, last_seq.unwrap_or(self.config.ftp_first_seq), now) {
            Err(error) => refuse(self, error),
            Ok((job, first)) => {
                self.file_runs.insert(
                    system_id,
                    FileRun {
                        request_id,
                        link,
                        component_id,
                        job,
                    },
                );
                self.send(link, &first.to_message((system_id, component_id)), now);
            }
        }
    }

    fn apply_file_step(&mut self, system_id: u8, step: file_transfer::Step, now: Instant) {
        let Some((link, component_id, request_id)) = self
            .file_runs
            .get(&system_id)
            .map(|r| (r.link, r.component_id, r.request_id))
        else {
            return;
        };
        for packet in &step.send {
            self.send(link, &packet.to_message((system_id, component_id)), now);
        }
        if let Some((offset, bytes)) = step.write {
            self.actions.push(Action::FileData {
                request_id,
                offset,
                bytes,
            });
        }
        if let Some(outcome) = step.done {
            self.end_file_run(system_id);
            self.files_done(request_id, outcome);
        }
    }

    fn end_file_run(&mut self, system_id: u8) -> Option<FileRun> {
        let run = self.file_runs.remove(&system_id)?;
        self.last_file_seq.insert(system_id, run.job.last_seq());
        Some(run)
    }

    /// Armed, or about to be: only folders may be read (ADR 0016).
    fn stop_files_when_armed(&mut self, system_id: u8, now: Instant) {
        let armed = self.registry.get(system_id).is_some_and(|v| v.armed());
        let arming = self.arming.get(&system_id).is_some_and(|&until| now < until);
        let stops = self
            .file_runs
            .get(&system_id)
            .is_some_and(|r| !r.job.allowed_while_armed());
        if (armed || arming) && stops {
            self.stop_files(system_id, FileError::Armed, now);
        }
    }

    /// An upload may go on for a moment to tidy up.
    fn stop_files(&mut self, system_id: u8, error: FileError, now: Instant) {
        if let Some(r) = self.file_runs.get_mut(&system_id) {
            let step = r.job.stop(error, now);
            self.apply_file_step(system_id, step, now);
        }
    }

    fn files_done(&mut self, request_id: u64, outcome: FileOutcome) {
        if let FileOutcome::Failed { error, done } = &outcome {
            tracing::warn!(request_id, ?error, done, "file request failed");
        }
        self.actions.push(Action::FilesDone { request_id, outcome });
    }

    /// A menu reply from the autopilot. It carries no address, only the id
    /// of the request it answers.
    fn on_menu_reply(
        &mut self,
        system_id: u8,
        component_id: u8,
        now: Instant,
        feed: impl FnOnce(&mut MenuRequest) -> MenuStep,
    ) {
        if let Some(r) = self.menu_runs.get_mut(&system_id)
            && r.component_id == component_id
        {
            let step = feed(&mut r.menu);
            self.apply_menu_step(system_id, step, now);
        }
    }

    fn apply_menu_step(&mut self, system_id: u8, step: MenuStep, now: Instant) {
        let Some((link, component_id, held)) = self
            .menu_runs
            .get(&system_id)
            .map(|r| (r.link, r.component_id, r.held))
        else {
            return;
        };
        if let Some(message) = step.send {
            // A late reply took the run on: what was held back is out of date.
            if let Some(r) = self.menu_runs.get_mut(&system_id) {
                r.check = None;
            }
            if held || !matches!(message, MavMessage::OSD_PARAM_CONFIG(_)) {
                self.send(link, &message, now);
            } else {
                if let Some(r) = self.menu_runs.get_mut(&system_id) {
                    r.check = Some(DisarmedCheck::new(message, now));
                }
                self.request_heartbeat(link, (system_id, component_id), now);
            }
        }
        if let Some(outcome) = step.done
            && let Some(run) = self.menu_runs.remove(&system_id)
        {
            self.next_menu_id = self.next_menu_id.max(run.menu.next_id());
            self.read_params_again(
                link,
                (system_id, run.component_id),
                run.menu.changed_params(),
                now,
            );
            self.osd_menu_done(run.request_id, outcome);
        }
    }

    /// Asks for single values, so the list matches the vehicle. While a list
    /// is being downloaded they are asked for after it.
    fn read_params_again(&mut self, link: LinkId, target: (u8, u8), names: Vec<String>, now: Instant) {
        let (target_system, target_component) = target;
        if let Some(download) = self.param_runs.get_mut(&target_system) {
            download.written.extend(names);
            return;
        }
        for name in names {
            let request = PARAM_REQUEST_READ_DATA {
                param_index: -1,
                target_system,
                target_component,
                param_id: CharArray::from(name.as_str()),
            };
            self.send(link, &MavMessage::PARAM_REQUEST_READ(request), now);
        }
    }

    fn osd_menu_done(&mut self, request_id: u64, outcome: MenuOutcome) {
        let result = match outcome {
            Ok(lines) => OsdMenuResult::Done { lines },
            Err(error) => {
                tracing::warn!(request_id, ?error, "OSD menu request failed");
                OsdMenuResult::Failed { error }
            }
        };
        self.actions.push(Action::OsdMenuDone { request_id, result });
    }

    fn param_set_done(&mut self, request_id: u64, result: ParamSetResult) {
        self.actions.push(Action::ParamSetDone { request_id, result });
    }

    fn params_done(&mut self, request_id: u64, result: ParamResult) {
        self.actions.push(Action::ParamsDone { request_id, result });
    }

    fn mission_done(&mut self, request_id: u64, result: MissionResult) {
        self.actions.push(Action::MissionDone { request_id, result });
    }

    fn action_done(&mut self, request_id: u64, result: ActionResult) {
        self.actions.push(Action::ActionDone { request_id, result });
    }

    /// Drops commands pending on a link that went away; their actions and
    /// mission transfers fail.
    fn forget_commands(&mut self, link: LinkId) {
        let lost: Vec<u8> = self
            .transfers
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.transfers.remove(&system_id) {
                tracing::warn!(system_id, "mission transfer: link lost");
                self.mission_done(
                    r.request_id,
                    MissionResult::Failed {
                        error: MissionError::LinkLost,
                    },
                );
            }
        }
        let lost: Vec<u8> = self
            .param_runs
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.param_runs.remove(&system_id) {
                tracing::warn!(system_id, "parameter download: link lost");
                for request_id in r.request_ids {
                    self.params_done(
                        request_id,
                        ParamResult::Failed {
                            error: ParamError::LinkLost,
                        },
                    );
                }
            }
        }
        let lost: Vec<u8> = self
            .param_writes
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.param_writes.remove(&system_id) {
                tracing::warn!(system_id, name = r.write.name(), "parameter write: link lost");
                self.param_set_done(
                    r.request_id,
                    ParamSetResult::Failed {
                        error: ParamError::LinkLost,
                    },
                );
            }
        }
        let lost: Vec<u8> = self
            .menu_runs
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.menu_runs.remove(&system_id) {
                self.next_menu_id = self.next_menu_id.max(r.menu.next_id());
                self.osd_menu_done(r.request_id, Err(OsdMenuError::LinkLost));
            }
        }
        let lost: Vec<u8> = self
            .log_runs
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.log_runs.remove(&system_id) {
                self.logs_done(r.request_id, LogOutcome::Failed(LogError::LinkLost));
            }
        }
        let lost: Vec<u8> = self
            .file_runs
            .iter()
            .filter(|(_, r)| r.link == link)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in lost {
            if let Some(r) = self.end_file_run(system_id) {
                self.files_done(r.request_id, r.job.lost());
            }
        }
        for purpose in self.commands.forget_link(link) {
            if let CommandPurpose::Action { run } = purpose
                && let Some(r) = self.runs.remove(&run)
            {
                if r.action == VehicleAction::StartAccelCalibration {
                    self.calibration(r.system_id).accel_not_started();
                }
                self.action_done(
                    r.request_id,
                    ActionResult::Unavailable {
                        reason: ActionUnavailable::NoLink,
                    },
                );
            }
        }
    }

    /// A guided target means nothing once the vehicle left GUIDED.
    fn clear_stale_guided_target(&mut self, system_id: u8) {
        let Some(vehicle) = self.registry.get(system_id) else {
            return;
        };
        if actions::guided_mode(vehicle.class()) != Some(vehicle.custom_mode)
            && self.telemetry.guided_target(system_id).is_some()
        {
            self.telemetry.set_guided_target(system_id, None);
        }
    }

    /// Attitude samples since the last call, for the fast HUD stream.
    pub fn take_attitude(&mut self) -> Vec<AttitudeSample> {
        self.telemetry.take_attitude()
    }

    /// The console backlog, oldest first.
    pub fn messages(&self) -> Vec<StatusMessage> {
        self.messages.all()
    }

    fn is_replay(&self, link: LinkId) -> bool {
        self.links
            .get(&link)
            .is_some_and(|l| matches!(l.request.config, LinkConfig::Replay { .. }))
    }

    /// Whether [`Self::send`] really sends on this link.
    fn can_send(&self, link: LinkId) -> bool {
        self.links.get(&link).is_some_and(|l| l.sm.is_open()) && !self.is_replay(link)
    }

    fn start_streams(&mut self, link: LinkId, system_id: u8, now: Instant) {
        if self.is_replay(link) {
            return; // the log already has whatever rates were set
        }
        let Some(rates) = self.wanted_rates(link, system_id) else {
            return;
        };
        self.streams.expect(link, system_id, now);
        self.request_rates(link, system_id, rates, now);
    }

    /// Starts the sequence of requests anew.
    fn request_rates(&mut self, link: LinkId, system_id: u8, rates: Vec<StreamRate>, now: Instant) {
        self.commands.forget_intervals(link, system_id);
        let step = self.streams.start_with(link, system_id, rates);
        self.apply_stream_step(link, system_id, step, now);
    }

    /// Asks again where a vehicle's heartbeats come but its requested
    /// messages stopped: most likely it restarted and forgot the rates.
    /// Not during a motor test: the first `SYSTEM_TIME` then tells of the
    /// reboot, and that stops the test.
    fn restart_silent_streams(&mut self, now: Instant) {
        let live: Vec<(LinkId, u8)> = self
            .registry
            .vehicles()
            .filter(|v| !self.motor_holds.contains_key(&v.system_id))
            .flat_map(|v| v.live_links(now).into_iter().map(|link| (link, v.system_id)))
            .collect();
        for (link, system_id) in live {
            if !self.streams.silent(link, system_id, now) {
                continue;
            }
            let Some(rates) = self.wanted_rates(link, system_id) else {
                continue;
            };
            tracing::info!(link, system_id, "telemetry stopped; requesting it again");
            self.request_rates(link, system_id, rates, now);
        }
    }

    /// The link's profile and what the open pages need.
    fn wanted_rates(&self, link: LinkId, system_id: u8) -> Option<Vec<StreamRate>> {
        let profile = self.links.get(&link)?.request.stream_profile;
        let mut rates = profile_rates(profile);
        for &(_, group) in self.page_streams.iter().filter(|(id, _)| *id == system_id) {
            rates.extend(group_rates(group, profile));
        }
        let kept = (system_id, StreamGroup::Calibration);
        if self.calibration_streams.contains(&system_id) && !self.page_streams.contains(&kept) {
            rates.extend(group_rates(kept.1, profile));
        }
        Some(rates)
    }

    fn set_page_streams(&mut self, system_id: u8, group: StreamGroup, enabled: bool, now: Instant) {
        let changed = if enabled {
            self.page_streams.insert((system_id, group))
        } else {
            self.page_streams.remove(&(system_id, group))
        };
        let kept = group == StreamGroup::Calibration && self.calibration_streams.contains(&system_id);
        if changed && !kept {
            self.request_group(system_id, group, enabled, now);
        }
    }

    /// Asks every live link for a group's messages, or for the vehicle's own
    /// rates again.
    fn request_group(&mut self, system_id: u8, group: StreamGroup, enabled: bool, now: Instant) {
        let links = self
            .registry
            .get(system_id)
            .map(|v| v.live_links(now))
            .unwrap_or_default();
        for link in links {
            if self.is_replay(link) {
                continue;
            }
            let Some(profile) = self.links.get(&link).map(|l| l.request.stream_profile) else {
                continue;
            };
            let rates = if enabled {
                group_rates(group, profile)
            } else {
                group_reset_rates(group)
            };
            if let Some(step) = self.streams.queue(link, system_id, rates) {
                self.apply_stream_step(link, system_id, step, now);
            }
        }
    }

    fn restart_streams(&mut self, system_id: u8, now: Instant) {
        let links = self
            .registry
            .get(system_id)
            .map(|v| v.live_links(now))
            .unwrap_or_default();
        for link in links {
            self.start_streams(link, system_id, now);
        }
    }

    fn apply_stream_step(&mut self, link: LinkId, system_id: u8, step: StreamStep, now: Instant) {
        let Some(component_id) = self.registry.get(system_id).map(|v| v.component_id) else {
            return;
        };
        match step {
            StreamStep::Request((message_id, interval_us)) => {
                let params = [message_id as f32, interval_us, 0., 0., 0., 0., 0.];
                let purpose = CommandPurpose::StreamInterval {
                    link,
                    system_id,
                    message_id,
                };
                // Interval requests are per link: send on *this* link.
                self.submit_command_on(
                    link,
                    system_id,
                    component_id,
                    MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
                    params,
                    purpose,
                    now,
                );
            }
            StreamStep::Fallback => {
                let profile = self
                    .links
                    .get(&link)
                    .map(|l| l.request.stream_profile)
                    .unwrap_or_default();
                tracing::warn!(
                    link,
                    system_id,
                    "SET_MESSAGE_INTERVAL not usable; falling back to REQUEST_DATA_STREAM"
                );
                let request = legacy_stream_request(system_id, component_id, fallback_rate_hz(profile));
                self.send(link, &request, now);
                self.warn(GcsWarning::StreamRatesFallback { link, system_id });
            }
            StreamStep::Done => tracing::debug!(link, system_id, "telemetry rates set"),
        }
    }

    // ---- routing ---------------------------------------------------------

    fn forward_to_outputs(&mut self, frame: &RawFrame) {
        for (id, out) in self.outputs.iter_mut().filter(|(_, o)| o.open) {
            out.tx_frames += 1;
            self.actions.push(Action::Send {
                id: *id,
                frame: frame.clone(),
            });
        }
    }

    /// A frame from another tool (e.g. a command from QGC) goes to the links
    /// of its target vehicle, or to every open link if it has no target.
    fn route_from_output(&mut self, frame: RawFrame, now: Instant) {
        let target = decode(&frame)
            .ok()
            .and_then(|m| m.target_system_id())
            .filter(|t| *t != 0);
        let links: Vec<LinkId> = match target.and_then(|t| self.registry.get(t)) {
            Some(vehicle) => vehicle.live_links(now),
            None => self
                .links
                .iter()
                .filter(|(_, l)| l.sm.is_open())
                .map(|(id, _)| *id)
                .collect(),
        };
        for id in links {
            if let Some(link) = self.links.get_mut(&id) {
                link.stats.on_tx(frame.bytes().len(), now);
            }
            self.actions.push(Action::Send {
                id,
                frame: frame.clone(),
            });
        }
    }

    /// Encodes a message as this GCS and sends it on one link.
    fn send(&mut self, id: LinkId, message: &MavMessage, now: Instant) {
        let Some(link) = self.links.get_mut(&id).filter(|l| l.sm.is_open()) else {
            return;
        };
        if matches!(link.request.config, LinkConfig::Replay { .. }) {
            return; // nobody to talk to
        }
        let header = FrameHeader {
            system_id: self.config.gcs_system_id,
            component_id: GCS_COMPONENT_ID,
            sequence: link.tx_sequence,
        };
        link.tx_sequence = link.tx_sequence.wrapping_add(1);
        let frame = encode(header, message, MavlinkVersion::V2);
        link.stats.on_tx(frame.bytes().len(), now);
        if let Some(inspector) = &mut self.inspector {
            inspector.add(MessageDirection::Sent, id, &frame, now);
        }
        self.actions.push(Action::Record { frame: frame.clone() });
        self.actions.push(Action::Send { id, frame });
    }

    fn warn(&mut self, warning: GcsWarning) {
        if !self.warnings.contains(&warning) {
            tracing::warn!(?warning, "GCS warning");
            self.warnings.push(warning);
        }
    }

    // ---- time ------------------------------------------------------------

    fn tick(&mut self, now: Instant) {
        let ids: Vec<LinkId> = self.links.keys().copied().collect();
        for id in ids {
            let Some(link) = self.links.get_mut(&id) else {
                continue;
            };
            match link.sm.tick(now) {
                Transition::Lost => tracing::warn!(link = id, "no heartbeat: link lost"),
                Transition::Reopen => self.actions.push(Action::Open {
                    id,
                    config: link.request.config.clone(),
                }),
                Transition::None | Transition::BecameConnected => {}
            }
        }

        let heartbeat_due = self
            .last_gcs_heartbeat
            .is_none_or(|t| now.duration_since(t) >= GCS_HEARTBEAT_PERIOD);
        if heartbeat_due {
            self.last_gcs_heartbeat = Some(now);
            let heartbeat = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: MavType::MAV_TYPE_GCS,
                autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
                base_mode: MavModeFlag::empty(),
                system_status: MavState::MAV_STATE_ACTIVE,
                mavlink_version: 3,
            });
            let open: Vec<LinkId> = self
                .links
                .iter()
                .filter(|(_, l)| l.sm.is_open())
                .map(|(id, _)| *id)
                .collect();
            for id in open {
                self.send(id, &heartbeat, now);
            }
        }

        let (resends, outcomes) = self.commands.tick(now);
        for (link, message) in resends {
            self.send(link, &message.into_message(), now);
        }
        for outcome in outcomes {
            self.on_command_outcome(outcome, now);
        }
        self.restart_silent_streams(now);

        let systems: Vec<u8> = self.motor_holds.keys().copied().collect();
        for system_id in systems {
            self.tick_motor_hold(system_id, now);
        }

        let systems: Vec<u8> = self.transfers.keys().copied().collect();
        for system_id in systems {
            if let Some(r) = self.transfers.get_mut(&system_id) {
                let outcome = r.transfer.tick(now);
                self.apply_mission_outcome(system_id, outcome, now);
            }
        }

        let systems: Vec<u8> = self.param_runs.keys().copied().collect();
        for system_id in systems {
            if let Some(r) = self.param_runs.get_mut(&system_id) {
                let outcome = r.download.tick(now);
                self.apply_param_outcome(system_id, outcome, now);
            }
        }

        let systems: Vec<u8> = self.param_writes.keys().copied().collect();
        for system_id in systems {
            let Some(r) = self.param_writes.get_mut(&system_id) else {
                continue;
            };
            let step = match &r.check {
                Some(check) if !check.expired(now) => continue,
                Some(_) if r.write.is_first_try() => WriteStep {
                    send: Vec::new(),
                    done: Some(Err(ParamError::NoLink)),
                },
                Some(_) => {
                    r.check = None;
                    r.write.stop_sending(ParamError::NoLink, now)
                }
                None => r.write.tick(now),
            };
            self.apply_write_step(system_id, step, now);
        }

        let systems: Vec<u8> = self.menu_runs.keys().copied().collect();
        for system_id in systems {
            let Some(r) = self.menu_runs.get_mut(&system_id) else {
                continue;
            };
            let step = match &r.check {
                Some(check) if !check.expired(now) => continue,
                Some(_) => MenuStep {
                    send: None,
                    done: Some(Err(OsdMenuError::NoLink)),
                },
                None => r.menu.tick(now),
            };
            self.apply_menu_step(system_id, step, now);
        }

        let systems: Vec<u8> = self.log_runs.keys().copied().collect();
        for system_id in systems {
            // Armed, the vehicle stops in the middle without a word.
            if self.registry.get(system_id).is_some_and(|v| v.armed()) {
                self.stop_logs(system_id, LogError::Armed, now);
            } else if let Some(r) = self.log_runs.get_mut(&system_id) {
                let step = r.job.tick(now);
                self.apply_log_step(system_id, step, now);
            }
        }

        let systems: Vec<u8> = self.file_runs.keys().copied().collect();
        for system_id in systems {
            self.stop_files_when_armed(system_id, now);
            if let Some(r) = self.file_runs.get_mut(&system_id) {
                let step = r.job.tick(now);
                self.apply_file_step(system_id, step, now);
            }
        }

        self.probe_params(now);

        for message in self.messages.tick(now) {
            self.actions.push(Action::Message(message));
        }
    }

    fn probe_params(&mut self, now: Instant) {
        let due: Vec<u8> = self
            .q_probes
            .iter()
            .filter(|(_, p)| now >= p.next_at)
            .map(|(sys, _)| *sys)
            .collect();
        for system_id in due {
            let Some(probe) = self.q_probes.get_mut(&system_id) else {
                continue;
            };
            if probe.attempts >= PARAM_PROBE_ATTEMPTS {
                // No answer: the build has no QuadPlane support. Stay a Plane.
                self.q_probes.remove(&system_id);
                continue;
            }
            probe.attempts += 1;
            probe.next_at = now + PARAM_PROBE_PERIOD;
            let Some(vehicle) = self.registry.get(system_id) else {
                continue;
            };
            let (Some(link), component_id) = (vehicle.command_link(now), vehicle.component_id) else {
                continue;
            };
            let request = PARAM_REQUEST_READ_DATA {
                param_index: -1,
                target_system: system_id,
                target_component: component_id,
                param_id: CharArray::from(Q_ENABLE),
            };
            self.send(link, &MavMessage::PARAM_REQUEST_READ(request), now);
        }
    }

    // ---- snapshot --------------------------------------------------------

    // ---- inspector -------------------------------------------------------

    /// Starts watching the traffic from zero, or stops.
    pub fn set_inspecting(&mut self, on: bool) {
        self.inspector = on.then(Inspector::default);
    }

    /// The inspector, while the page is open.
    pub fn inspector_mut(&mut self) -> Option<&mut Inspector> {
        self.inspector.as_mut()
    }

    pub fn inspector_snapshot(&self, now: Instant) -> Option<InspectorSnapshot> {
        let link_name = |id| {
            let link = self.links.get(&id).map(|l| l.name.clone());
            link.or_else(|| {
                self.outputs.get(&id).map(|o| {
                    let OutputConfig::UdpSend { host, port } = &o.config;
                    format!("{host}:{port}")
                })
            })
        };
        self.inspector.as_ref().map(|i| i.snapshot(now, link_name))
    }

    pub fn snapshot(&self, now: Instant) -> GcsSnapshot {
        let mut vehicles = self.registry.snapshot(now, self.config.heartbeat_timeout);
        for v in &mut vehicles {
            v.telemetry = self.telemetry.snapshot(v.system_id, now);
            v.mission_transfer = self.transfers.get(&v.system_id).map(|r| r.transfer.progress());
            v.param_transfer = self.param_runs.get(&v.system_id).map(|r| r.download.progress());
            v.log_transfer = self.log_runs.get(&v.system_id).map(|r| r.job.progress(now));
            v.file_transfer = self.file_runs.get(&v.system_id).map(|r| r.job.progress(now));
            if let Some(calibration) = self.calibrations.get(&v.system_id) {
                v.calibration = calibration.snapshot(now);
            }
            v.starting = is_starting(
                self.registry.uptime(v.system_id, now),
                self.telemetry.ekf_starting(v.system_id),
            );
            v.reboots = self.reboots.get(&v.system_id).copied().unwrap_or_default();
            v.param_revision = self.param_lists.get(&v.system_id).map(|s| s.list.revision);
        }
        let links = self
            .links
            .iter()
            .map(|(id, l)| LinkInfo {
                id: *id,
                name: l.name.clone(),
                config: l.request.config.clone(),
                stream_profile: l.request.stream_profile,
                state: l.sm.state(),
                error: l.error.clone(),
                retry_in_ms: l.sm.retry_in(now).map(crate::stats::millis),
                stats: l.stats.snapshot(now),
                vehicle_sysids: vehicles
                    .iter()
                    .filter(|v| v.links.contains(id))
                    .map(|v| v.system_id)
                    .collect(),
            })
            .collect();
        let outputs = self
            .outputs
            .iter()
            .map(|(id, o)| OutputInfo {
                id: *id,
                config: o.config.clone(),
                open: o.open,
                error: o.error.clone(),
                tx_frames: o.tx_frames as f64,
                rx_frames: o.rx_frames as f64,
            })
            .collect();
        GcsSnapshot {
            links,
            outputs,
            vehicles,
            tlog: None,
            warnings: self.warnings.clone(),
            update_blocker: self.update_blocker(now),
        }
    }

    /// What goes on that closing the app would cut off. A vehicle that was
    /// armed when it was last heard counts as armed: it may still fly.
    fn update_blocker(&self, now: Instant) -> Option<UpdateBlocker> {
        let motor = || {
            self.motor_holds
                .keys()
                .chain(self.motor_spun.keys())
                .any(|&system_id| self.motor_may_run(system_id, now))
        };
        let armed =
            || self.registry.vehicles().any(|v| v.armed()) || self.arming.values().any(|&until| now < until);
        let calibration = || {
            self.calibrations
                .values()
                .any(|c| c.busy(now) || c.compass_unfinished())
        };
        let transfer = !(self.transfers.is_empty()
            && self.param_runs.is_empty()
            && self.param_writes.is_empty()
            && self.menu_runs.is_empty()
            && self.log_runs.is_empty()
            && self.file_runs.is_empty());
        if motor() {
            Some(UpdateBlocker::MotorTest)
        } else if armed() {
            Some(UpdateBlocker::Armed)
        } else if calibration() {
            Some(UpdateBlocker::Calibration)
        } else if transfer {
            Some(UpdateBlocker::Transfer)
        } else if !self.runs.is_empty() {
            Some(UpdateBlocker::Command)
        } else {
            None
        }
    }

    /// The vehicle class, for tests and logs.
    pub fn vehicle_class(&self, system_id: u8) -> Option<VehicleClass> {
        self.registry.get(system_id).map(|v| v.class())
    }
}

/// `REQUEST_DATA_STREAM(MAV_DATA_STREAM_ALL)`. Deprecated in MAVLink since
/// 2015 but still honoured by ArduPilot; used only when
/// `SET_MESSAGE_INTERVAL` is unavailable.
#[allow(deprecated)]
fn legacy_stream_request(system_id: u8, component_id: u8, rate_hz: u16) -> MavMessage {
    use gcs_proto::dialect::{MavDataStream, REQUEST_DATA_STREAM_DATA};
    MavMessage::REQUEST_DATA_STREAM(REQUEST_DATA_STREAM_DATA {
        req_message_rate: rate_hz,
        target_system: system_id,
        target_component: component_id,
        req_stream_id: MavDataStream::MAV_DATA_STREAM_ALL,
        start_stop: 1,
    })
}

/// `MAV_CMD_REQUEST_AUTOPILOT_CAPABILITIES`: superseded by
/// `MAV_CMD_REQUEST_MESSAGE`, kept for firmware older than ArduPilot 4.0.
#[allow(deprecated)]
fn legacy_capabilities_command() -> MavCmd {
    MavCmd::MAV_CMD_REQUEST_AUTOPILOT_CAPABILITIES
}

/// Builds the MAVLink command for one action step.
fn command_message(system_id: u8, component_id: u8, step: Step) -> CommandMessage {
    match step {
        Step::Long { command, params } => CommandMessage::long(system_id, component_id, command, params),
        Step::Int {
            command,
            frame,
            params: [param1, param2, param3, param4],
            lat_deg,
            lon_deg,
            alt_m,
        } => CommandMessage::Int(COMMAND_INT_DATA {
            param1,
            param2,
            param3,
            param4,
            x: (lat_deg * 1e7).round() as i32,
            y: (lon_deg * 1e7).round() as i32,
            z: alt_m,
            command,
            target_system: system_id,
            target_component: component_id,
            frame,
            current: 0,
            autocontinue: 0,
        }),
    }
}

/// `MAV_CMD_DO_SET_MODE` → `DO_SET_MODE`.
fn command_name(command: MavCmd) -> String {
    let name = format!("{command:?}");
    name.strip_prefix("MAV_CMD_").unwrap_or(&name).to_owned()
}

fn rejection(result: MavResult) -> CommandRejection {
    match result {
        MavResult::MAV_RESULT_TEMPORARILY_REJECTED => CommandRejection::TemporarilyRejected,
        MavResult::MAV_RESULT_DENIED => CommandRejection::Denied,
        MavResult::MAV_RESULT_UNSUPPORTED => CommandRejection::Unsupported,
        MavResult::MAV_RESULT_CANCELLED => CommandRejection::Cancelled,
        MavResult::MAV_RESULT_COMMAND_LONG_ONLY => CommandRejection::CommandLongOnly,
        MavResult::MAV_RESULT_COMMAND_INT_ONLY => CommandRejection::CommandIntOnly,
        MavResult::MAV_RESULT_COMMAND_UNSUPPORTED_MAV_FRAME => CommandRejection::UnsupportedFrame,
        MavResult::MAV_RESULT_NOT_IN_CONTROL => CommandRejection::NotInControl,
        // IN_PROGRESS never ends a command; ACCEPTED is not a rejection.
        MavResult::MAV_RESULT_FAILED | MavResult::MAV_RESULT_IN_PROGRESS | MavResult::MAV_RESULT_ACCEPTED => {
            CommandRejection::Failed
        }
    }
}

/// A readable name for a link without a user-given one.
pub fn default_link_name(config: &LinkConfig) -> String {
    match config {
        LinkConfig::Serial { port, baud } => {
            let short = port.rsplit(['/', '\\']).next().unwrap_or(port);
            format!("{short} · {baud}")
        }
        LinkConfig::UdpListen { port, .. } => format!("UDP :{port}"),
        LinkConfig::UdpConnect { host, port } => format!("UDP {host}:{port}"),
        LinkConfig::Tcp { host, port } => format!("TCP {host}:{port}"),
        LinkConfig::Replay { path, .. } => {
            let short = path.rsplit(['/', '\\']).next().unwrap_or(path);
            format!("Replay {short}")
        }
    }
}

#[cfg(test)]
mod tests;
