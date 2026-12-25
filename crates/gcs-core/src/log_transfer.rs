//! Listing and downloading DataFlash logs, as pure state machines fed with
//! `LOG_ENTRY` and `LOG_DATA` messages and clock ticks (ADR 0015).
//!
//! How ArduPilot answers (`libraries/AP_Logger/AP_Logger_MAVLinkLogTransfer.cpp`,
//! d0846bf):
//! * `LOG_REQUEST_LIST(start, end)` → one `LOG_ENTRY` per log. Without logs a
//!   single entry with id 0 comes. `last_log_num` is the end of the *asked*
//!   range, `num_logs` the number of logs.
//! * `LOG_REQUEST_DATA(id, ofs, count)` → `LOG_DATA` packets of 90 bytes. The
//!   last one is shorter, or the one that reaches `ofs + count`. A read error
//!   on the vehicle looks like the end of the log (a packet with no data).
//! * **While it answers, further requests are dropped**: silently on the same
//!   link, with the text "Log download in progress" on another one and for a
//!   list. So one request runs at a time, and holes are asked for after it.
//! * It pauses while the GCS heartbeat is older than 3 s, and ignores every
//!   log request while armed.
//! * `LOG_REQUEST_END` stops the transfer and resumes normal logging.
//! * **It doesn't slow down for a radio.** It sends as fast as its serial port
//!   takes the data and ignores `RADIO_STATUS.txbuf`. An ELRS receiver has room
//!   for 1024 bytes, so a whole log at once drowns the telemetry and is lost.
//! * After the last byte asked for it closes the log. If it also logs while
//!   disarmed (`LOG_DISARMED`), it then starts a new log within a second
//!   (`AP_Logger_File::periodic_1Hz`; seen in the simulator: 10 logs in 10 s).
//!
//! So a download asks for a small part, waits for all of it and measures how
//! fast it came. Only a fast link is asked for the rest at once.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    LOG_DATA_DATA, LOG_ENTRY_DATA, LOG_REQUEST_DATA_DATA, LOG_REQUEST_END_DATA, LOG_REQUEST_LIST_DATA,
    MavMessage, PARAM_REQUEST_READ_DATA,
};
use gcs_types::{LogError, LogTransfer, VehicleLog};

use crate::ranges::Ranges;

/// Data bytes in one `LOG_DATA`.
pub const DATA_LEN: u32 = 90;
/// Silence after which the rest of a log is asked for again.
pub const DATA_TIMEOUT: Duration = Duration::from_millis(1000);
/// Requests without a single new byte before the download gives up.
pub const DATA_RETRIES: u8 = 15;
/// Silence after which missing entries are asked for again. Longer than for
/// data: the vehicle opens each log file to answer, which is slow on a full card.
pub const LIST_TIMEOUT: Duration = Duration::from_millis(3000);
pub const LIST_RETRIES: u8 = 4;
/// The first part of a log: 436 bytes on the air, so telemetry still fits
/// into a radio's buffer beside it.
const FIRST_WINDOW: u32 = 4 * DATA_LEN;
const MIN_WINDOW: u32 = 2 * DATA_LEN;
/// Largest part a slow link grows to: 654 bytes on the air.
const SLOW_WINDOW: u32 = 6 * DATA_LEN;
/// From this part on, a round says enough about the speed to ask for the rest.
const OPEN_WINDOW: u32 = 16 * DATA_LEN;
/// A link that answers a part sooner than this gets a larger one. ELRS needs
/// about 0.3 s for the first part.
const FAST_ROUND: Duration = Duration::from_millis(200);
/// So many slow rounds in a row make a slow link; one may be a hiccup.
const SLOW_ROUNDS: u8 = 2;
/// After so many losses, a part that seems to come fast proves nothing: some
/// links deliver what they carried slowly in one go.
const OVERSHOOTS: u8 = 2;
/// A round that takes longer keeps the telemetry waiting.
const LONG_ROUND: Duration = Duration::from_millis(500);
/// At this speed a link is no slow radio (USB measured: 207 kB/s).
const FAST_BYTES_PER_S: f32 = 20_000.0;
/// Pause between two requests to stop a transfer that goes on.
const END_AGAIN: Duration = Duration::from_secs(1);
/// A stopped transfer that was silent for so long has ended.
const STOP_QUIET: Duration = Duration::from_secs(5);
/// Not 0: the vehicle logs while disarmed (1 always, 2 not on USB, 3 keeps
/// only logs with a flight).
const LOG_DISARMED: &str = "LOG_DISARMED";
/// Holes this close together are asked for as one.
const CLOSE_HOLES: u32 = 10 * DATA_LEN;
/// `LOG_REQUEST_LIST.end` for "up to the last log".
const LAST_LOG: u16 = 0xffff;
/// 2000-01-01 00:00 UTC. An earlier file time comes from a clock that was not
/// set: without GPS a flight controller's card gets the empty date of the FAT
/// file system, 1980-01-01.
const OLDEST_FILE_TIME_UTC_S: u32 = 946_684_800;
/// Averages over less time than this say nothing.
const RATE_AFTER: Duration = Duration::from_secs(1);
/// What ArduPilot says when a transfer is already running.
const BUSY_TEXT: &str = "Log download in progress";

/// What the pilot asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogOp {
    List,
    Download(VehicleLog),
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq)]
pub enum LogOutcome {
    Listed(Vec<VehicleLog>),
    /// The log is complete at this length.
    Downloaded {
        bytes: u32,
        shorter: bool,
    },
    Failed(LogError),
}

/// What the caller must do after feeding a job.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub send: Vec<MavMessage>,
    /// Bytes to store at this offset.
    pub write: Option<(u32, Vec<u8>)>,
    pub done: Option<LogOutcome>,
}

impl Step {
    fn send(message: MavMessage) -> Self {
        Self {
            send: vec![message],
            ..Self::default()
        }
    }

    fn fail(error: LogError) -> Self {
        Self {
            done: Some(LogOutcome::Failed(error)),
            ..Self::default()
        }
    }
}

/// Stops whatever log transfer the vehicle runs.
pub fn end_request(target: (u8, u8)) -> MavMessage {
    MavMessage::LOG_REQUEST_END(LOG_REQUEST_END_DATA {
        target_system: target.0,
        target_component: target.1,
    })
}

/// A list or download running with one vehicle.
#[derive(Debug)]
pub enum LogJob {
    List(LogList),
    Download(LogDownload),
}

impl LogJob {
    pub fn start(target: (u8, u8), op: LogOp, now: Instant) -> Result<(Self, MavMessage), LogError> {
        match op {
            LogOp::List => {
                let list = LogList::new(target, now);
                let first = list.request(0, LAST_LOG);
                Ok((Self::List(list), first))
            }
            LogOp::Download(log) if log.size_bytes == 0 => Err(LogError::Empty),
            LogOp::Download(log) => {
                let mut download = LogDownload::new(target, log, now);
                let first = download.request(now);
                Ok((Self::Download(download), first))
            }
        }
    }

    pub fn on_entry(&mut self, entry: &LOG_ENTRY_DATA, now: Instant) -> Step {
        match self {
            Self::List(list) => list.on_entry(entry, now),
            Self::Download(_) => Step::default(),
        }
    }

    pub fn on_data(&mut self, data: &LOG_DATA_DATA, now: Instant) -> Step {
        match self {
            Self::List(list) => list.on_data(now),
            Self::Download(download) => download.on_data(data, now),
        }
    }

    /// A `PARAM_VALUE` from the autopilot.
    pub fn on_param(&mut self, name: &str, value: f32, now: Instant) -> Step {
        match self {
            Self::Download(download) if name == LOG_DISARMED => download.on_logs_disarmed(value != 0.0, now),
            _ => Step::default(),
        }
    }

    /// The log being downloaded.
    pub fn log_id(&self) -> Option<u16> {
        match self {
            Self::List(_) => None,
            Self::Download(download) => Some(download.log.id),
        }
    }

    /// A `STATUSTEXT` from the autopilot: the only sign that the vehicle
    /// serves another ground station.
    pub fn on_text(&mut self, text: &str) -> Step {
        let heard = match self {
            Self::List(list) => !list.entries.is_empty() || list.ended_other,
            Self::Download(download) => download.have.total() > 0 || download.ended_other.is_some(),
        };
        if text.starts_with(BUSY_TEXT) && !heard {
            return Step::fail(LogError::VehicleBusy);
        }
        Step::default()
    }

    pub fn tick(&mut self, now: Instant) -> Step {
        match self {
            Self::List(list) => list.tick(now),
            Self::Download(download) => download.tick(now),
        }
    }

    pub fn progress(&self, now: Instant) -> LogTransfer {
        match self {
            Self::List(list) => LogTransfer {
                log_id: None,
                done: list.entries.len() as u32,
                total: list.count.map(u32::from),
                bytes_per_s: None,
            },
            Self::Download(d) => {
                let elapsed = now.saturating_duration_since(d.started);
                LogTransfer {
                    log_id: Some(d.log.id),
                    done: d.have.total(),
                    total: Some(d.end()),
                    bytes_per_s: (elapsed >= RATE_AFTER)
                        .then(|| d.have.total() as f32 / elapsed.as_secs_f32()),
                }
            }
        }
    }
}

/// Reads the list of logs.
#[derive(Debug)]
pub struct LogList {
    target: (u8, u8),
    entries: BTreeMap<u16, VehicleLog>,
    /// `num_logs`, once an entry arrived.
    count: Option<u16>,
    /// Highest log id.
    last: u16,
    /// End of the range asked for last.
    asked_to: u16,
    last_activity: Instant,
    retries: u8,
    /// We stopped a transfer that was still running on this link.
    ended_other: bool,
}

impl LogList {
    fn new(target: (u8, u8), now: Instant) -> Self {
        Self {
            target,
            entries: BTreeMap::new(),
            count: None,
            last: 0,
            asked_to: LAST_LOG,
            last_activity: now,
            retries: 0,
            ended_other: false,
        }
    }

    fn request(&self, start: u16, end: u16) -> MavMessage {
        MavMessage::LOG_REQUEST_LIST(LOG_REQUEST_LIST_DATA {
            start,
            end,
            target_system: self.target.0,
            target_component: self.target.1,
        })
    }

    /// The first run of ids still missing; `None` when the list is complete.
    fn missing(&self) -> Option<(u16, u16)> {
        let Some(count) = self.count else {
            return Some((0, LAST_LOG));
        };
        let first = self.last.saturating_sub(count).saturating_add(1);
        let start = (first..=self.last).find(|id| !self.entries.contains_key(id))?;
        let end = (start..=self.last)
            .take_while(|id| !self.entries.contains_key(id))
            .last()
            .unwrap_or(start);
        Some((start, end))
    }

    fn next(&mut self) -> Step {
        match self.missing() {
            None => Step {
                done: Some(LogOutcome::Listed(self.entries.values().copied().collect())),
                ..Step::default()
            },
            Some((start, end)) => {
                self.asked_to = end;
                Step::send(self.request(start, end))
            }
        }
    }

    fn on_entry(&mut self, entry: &LOG_ENTRY_DATA, now: Instant) -> Step {
        self.last_activity = now;
        self.retries = 0;
        self.count = Some(entry.num_logs);
        if entry.num_logs == 0 {
            self.entries.clear();
            self.last = 0;
            return self.next();
        }
        self.last = self.last.max(entry.last_log_num).max(entry.id);
        self.entries.insert(
            entry.id,
            VehicleLog {
                id: entry.id,
                time_utc_s: known_time(entry.time_utc),
                size_bytes: entry.size,
            },
        );
        // Ask for the rest only when the vehicle has answered the last request.
        if self.missing().is_none() || entry.id >= self.asked_to.min(self.last) {
            return self.next();
        }
        Step::default()
    }

    /// Log data nobody here asked for: a download this app started earlier
    /// still runs on this link, and the vehicle refuses the list until it ends.
    fn on_data(&mut self, now: Instant) -> Step {
        if self.ended_other {
            return Step::default();
        }
        self.ended_other = true;
        self.last_activity = now;
        let mut step = self.next();
        step.send.insert(0, end_request(self.target));
        step
    }

    fn tick(&mut self, now: Instant) -> Step {
        if now.saturating_duration_since(self.last_activity) < LIST_TIMEOUT {
            return Step::default();
        }
        if self.retries >= LIST_RETRIES {
            return Step::fail(LogError::TimedOut {
                done: self.entries.len() as u32,
                total: self.count.map(u32::from),
            });
        }
        self.retries += 1;
        self.last_activity = now;
        self.next()
    }
}

/// Downloads one log.
#[derive(Debug)]
pub struct LogDownload {
    target: (u8, u8),
    log: VehicleLog,
    have: Ranges,
    /// Where the log really ended, if before the size in the list.
    ended_at: Option<u32>,
    /// Where the vehicle stopped early once. The same place twice is the end;
    /// once may be a read error on its card.
    stopped_at: Option<u32>,
    /// How much to ask for at once. `None` is the whole rest, on a fast link.
    window: Option<u32>,
    /// The range asked for last, when, and how much had arrived by then.
    asked_from: u32,
    asked_to: u32,
    asked_at: Instant,
    had: u32,
    /// The last request followed a silence, so late packets of the one before
    /// may answer it: its time says nothing about the link.
    asked_again: bool,
    /// When the first packet of the asked range came, and its length. The
    /// time before it is the link's delay and the vehicle opening the file.
    first: Option<(Instant, u32)>,
    /// Slow rounds in a row. On a slow link the vehicle is idle between many
    /// requests.
    slow_rounds: u8,
    /// How often more was asked for than the link could carry.
    overshoots: u8,
    /// Asked for the whole rest at least once.
    opened: bool,
    /// Whether the vehicle logs while disarmed; `None` until it told.
    logs_disarmed: Option<bool>,
    /// Waiting for `LOG_DISARMED` instead of data.
    asking_setting: bool,
    started: Instant,
    last_activity: Instant,
    retries: u8,
    /// When we last stopped another transfer still running on this link.
    ended_other: Option<Instant>,
}

impl LogDownload {
    fn new(target: (u8, u8), log: VehicleLog, now: Instant) -> Self {
        Self {
            target,
            log,
            have: Ranges::default(),
            ended_at: None,
            stopped_at: None,
            window: Some(FIRST_WINDOW),
            asked_from: 0,
            asked_to: 0,
            asked_at: now,
            had: 0,
            asked_again: false,
            first: None,
            slow_rounds: 0,
            overshoots: 0,
            opened: false,
            logs_disarmed: None,
            asking_setting: false,
            started: now,
            last_activity: now,
            retries: 0,
            ended_other: None,
        }
    }

    fn end(&self) -> u32 {
        self.ended_at.unwrap_or(self.log.size_bytes)
    }

    /// The hole to ask for next.
    fn hole(&self) -> Option<(u32, u32)> {
        let Some(window) = self.window else {
            return self.have.first_gap_merged(self.end(), CLOSE_HOLES);
        };
        let (start, _) = self.have.first_gap(self.end())?;
        let limit = start.saturating_add(window).min(self.end());
        self.have.first_gap_merged(limit, CLOSE_HOLES.min(window / 4))
    }

    fn request(&mut self, now: Instant) -> MavMessage {
        let (start, end) = self.hole().unwrap_or((self.end(), self.end()));
        self.asked_from = start;
        self.asked_to = end;
        self.asked_at = now;
        self.had = self.have.total();
        self.first = None;
        MavMessage::LOG_REQUEST_DATA(LOG_REQUEST_DATA_DATA {
            ofs: start,
            count: end - start,
            id: self.log.id,
            target_system: self.target.0,
            target_component: self.target.1,
        })
    }

    /// Sizes the next part by how the last one arrived. `silent`: its end
    /// never came.
    fn learn(&mut self, silent: bool, now: Instant) {
        let took = now.saturating_duration_since(self.asked_at);
        let lost = silent || self.have.first_gap(self.asked_to).is_some();
        let bytes = self.have.total() - self.had;
        let per_s = |bytes: u32, time: Duration| bytes as f32 / time.as_secs_f32().max(0.001);
        let Some(window) = self.window else {
            if silent || (lost && per_s(bytes, took) < FAST_BYTES_PER_S) {
                self.window = Some(FIRST_WINDOW);
                self.overshoots = self.overshoots.saturating_add(1);
            }
            return;
        };
        if lost && window > SLOW_WINDOW {
            self.overshoots = self.overshoots.saturating_add(1);
        }
        // How fast the packets followed each other; one alone doesn't tell.
        let streamed = self
            .first
            .filter(|&(_, len)| bytes > len)
            .is_some_and(|(at, len)| {
                per_s(bytes - len, now.saturating_duration_since(at)) >= FAST_BYTES_PER_S
            });
        let fast = took < FAST_ROUND || (streamed && self.overshoots < OVERSHOOTS);
        if fast {
            self.slow_rounds = 0;
        } else if !silent && !self.asked_again && bytes > DATA_LEN {
            self.slow_rounds = self.slow_rounds.saturating_add(1);
        }
        let next = if lost {
            window / 2 / DATA_LEN * DATA_LEN
        } else if self.asked_again || self.asked_to - self.asked_from < window {
            window
        } else if fast {
            if window >= OPEN_WINDOW && (streamed || per_s(bytes, took) >= FAST_BYTES_PER_S) {
                self.window = None;
                if !std::mem::replace(&mut self.opened, true) {
                    // Between two requests a vehicle that logs while disarmed
                    // may start a new log, and on a full card that shifts the
                    // numbers of the logs. One request for all of it can't mix
                    // two logs, and what we have so far is a few kB.
                    self.have = Ranges::default();
                }
                return;
            }
            window.saturating_mul(2)
        } else if window < SLOW_WINDOW {
            window + DATA_LEN
        } else if took > LONG_ROUND {
            SLOW_WINDOW
        } else {
            window
        };
        self.window = Some(next.max(MIN_WINDOW));
    }

    /// The vehicle told whether it logs while disarmed.
    fn on_logs_disarmed(&mut self, on: bool, now: Instant) -> Step {
        let mut step = Step::default();
        self.logs_disarmed = Some(on);
        if std::mem::take(&mut self.asking_setting) {
            self.last_activity = now;
            self.retries = 0;
            self.next(&mut step, now);
        }
        step
    }

    /// Asks for the next hole, or finishes.
    fn next(&mut self, step: &mut Step, now: Instant) {
        match self.hole() {
            Some(_)
                if self.slow_rounds >= SLOW_ROUNDS
                    && self.window.is_some()
                    && self.logs_disarmed != Some(false) =>
            {
                if self.logs_disarmed == Some(true) {
                    step.done = Some(LogOutcome::Failed(LogError::LogsWhileDisarmed));
                    return;
                }
                self.asking_setting = true;
                step.send
                    .push(MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
                        param_index: -1,
                        target_system: self.target.0,
                        target_component: self.target.1,
                        param_id: LOG_DISARMED.into(),
                    }));
            }
            Some(_) => step.send.push(self.request(now)),
            None => {
                step.done = Some(LogOutcome::Downloaded {
                    bytes: self.end(),
                    shorter: self.end() < self.log.size_bytes,
                });
            }
        }
    }

    fn on_data(&mut self, data: &LOG_DATA_DATA, now: Instant) -> Step {
        let mut step = Step::default();
        if data.id != self.log.id {
            // An earlier download still runs on this link; until it ends the
            // vehicle drops our request without a word.
            let due = |at| now.saturating_duration_since(at) >= END_AGAIN;
            if self.ended_other.is_none_or(due) {
                self.ended_other = Some(now);
                self.last_activity = now;
                step.send.push(end_request(self.target));
                step.send.push(self.request(now));
            }
            return step;
        }
        self.last_activity = now;
        let count = u32::from(data.count).min(DATA_LEN);
        let end = data.ofs.saturating_add(count).min(self.end());
        if (self.asked_from..self.asked_to).contains(&data.ofs) && self.first.is_none() {
            self.first = Some((now, count));
        }
        if data.ofs < end {
            let before = self.have.total();
            self.have.insert(data.ofs, end);
            if self.have.total() > before {
                self.retries = 0;
                let len = (end - data.ofs) as usize;
                step.write = Some((data.ofs, data.data[..len].to_vec()));
            }
        }
        if count < DATA_LEN && end < self.end() {
            if self.stopped_at == Some(end) && count == 0 {
                // Nothing at all, or data further on: not the end of the log
                // but a place the vehicle can't read.
                if end == 0 || self.have.end() > end {
                    step.send.push(end_request(self.target));
                    step.done = Some(LogOutcome::Failed(LogError::Unreadable));
                    return step;
                }
                tracing::warn!(
                    id = self.log.id,
                    end,
                    size = self.log.size_bytes,
                    "log is shorter than listed"
                );
                self.ended_at = Some(end);
            }
            self.stopped_at = Some(end);
            self.asked_again = false;
            self.next(&mut step, now);
            return step;
        }
        // After a silence the vehicle may still answer an earlier, longer
        // request and drop the new one. Its packets lie behind the asked
        // range; asking again for each of them would flood the link.
        let answered = data.ofs < self.asked_to && end >= self.asked_to;
        if answered || end >= self.end() || self.have.first_gap(self.end()).is_none() {
            if answered {
                self.learn(false, now);
            }
            self.asked_again = false;
            self.next(&mut step, now);
        }
        step
    }

    fn tick(&mut self, now: Instant) -> Step {
        if now.saturating_duration_since(self.last_activity) < DATA_TIMEOUT {
            return Step::default();
        }
        if self.retries >= DATA_RETRIES {
            return Step::fail(LogError::TimedOut {
                done: self.have.total(),
                total: Some(self.end()),
            });
        }
        self.retries += 1;
        self.last_activity = now;
        let mut step = Step::default();
        if !self.asking_setting {
            if self.window.is_none() {
                // The vehicle may still be sending all of the rest.
                step.send.push(end_request(self.target));
            }
            self.learn(true, now);
            self.asked_again = true;
        }
        self.next(&mut step, now);
        step
    }
}

/// Stops a transfer again when its data keeps coming: the request to end it
/// may be lost on the way, and the vehicle would send the log to its end.
#[derive(Debug)]
pub struct LogStop {
    log_id: u16,
    asked_at: Instant,
    heard_at: Instant,
    left: u8,
}

impl LogStop {
    pub fn new(log_id: u16, now: Instant) -> Self {
        Self {
            log_id,
            asked_at: now,
            heard_at: now,
            left: DATA_RETRIES,
        }
    }

    /// Whether to ask again, now that this packet came. After a pause it
    /// belongs to a new transfer, which another ground station asked for.
    pub fn on_data(&mut self, data: &LOG_DATA_DATA, now: Instant) -> bool {
        if data.id != self.log_id {
            return false;
        }
        if now.saturating_duration_since(self.heard_at) >= STOP_QUIET {
            self.left = 0;
        }
        self.heard_at = now;
        let due = self.left > 0 && now.saturating_duration_since(self.asked_at) >= END_AGAIN;
        if due {
            self.left -= 1;
            self.asked_at = now;
        }
        due
    }
}

/// The time of a file on the vehicle; `None` if the vehicle didn't know the time.
pub(crate) fn known_time(utc_s: u32) -> Option<u32> {
    (utc_s >= OLDEST_FILE_TIME_UTC_S).then_some(utc_s)
}

#[cfg(test)]
mod tests;
