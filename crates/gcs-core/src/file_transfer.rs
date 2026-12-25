//! Files on the vehicle over MAVLink FTP (ADR 0016): reading folders,
//! downloads, uploads, deleting and renaming, as pure state machines. One job
//! runs per vehicle at a time.
//!
//! How ArduPilot answers (`libraries/GCS_MAVLink/GCS_FTP.cpp`, d0846bf):
//!
//! * **Folders.** `ListDirectory(path, offset)` answers with the entries that
//!   fit one packet, after skipping `offset` of them: `F<name>\t<size>\0` or
//!   `D<name>\0`. The end is `Nak(EOF)`, also for an empty folder.
//!   `ListDirectoryWithTime` adds `\t<seconds>` to both, and `S\0` for an entry
//!   it cannot show, which counts. Older firmware answers an unknown request
//!   with `Fail`, newer with `UnknownCommand`; then the plain list is asked for.
//!   Older firmware also ends an entry with two zeros: an empty entry is
//!   not counted.
//! * **Writing.** `CreateFile` empties the file at once, `WriteFile` is
//!   acknowledged one by one, and `TerminateSession` closes it and reports
//!   a failed close. A write that did not fit is acknowledged all the same, so
//!   the file is checked with `CalcFileCRC32` afterwards.
//! * **Renaming** onto a file that exists replaces it on Linux and SITL, and
//!   fails on the FAT cards of flight controllers.
//! * **Deleting.** One call removes a file or an empty folder.
//! * **Armed** or not, it does all of this: the rule that only folders may be
//!   read while armed is ours. Telemetry is slowed to a quarter meanwhile.
//!
//! An upload goes to `<name>.part` first and takes its real name when the
//! vehicle's checksum matches. A file with the real name is therefore always
//! whole, and scripting, which loads only `*.lua`, never sees half a script.
//!
//! All jobs share one FTP session of their own: ArduPilot has five for
//! everyone and keeps one reserved for 3 s after its last request. Sequence
//! numbers go on from job to job, because a request with the number of the last
//! one is answered with the last answer, without being carried out.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gcs_types::{FileChange, FileError, FileRemoval, FileTask, FileTransfer, VehicleFile};

use crate::ftp::{
    self, FileRead, FtpError, MAX_DATA, MAX_RETRIES, NakCode, Opcode, Packet, REPLY_TIMEOUT, SEQ_STEP,
};
use crate::log_transfer::known_time;

/// The session of all file jobs. Parameter downloads count up from 1.
pub const SESSION: u8 = 0;
/// ArduPilot wants the path to end inside the data.
const MAX_PATH: usize = MAX_DATA - 1;
/// Ending of a file that is still being uploaded.
const PART: &str = ".part";
/// Uploads are kept in memory and take one round trip per 239 bytes.
pub const MAX_UPLOAD: usize = 16 * 1024 * 1024;
/// Most entries and nested folders read in one go.
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 16;
/// The vehicle reads the whole file for its checksum; a card manages at least
/// this much in the time one resend adds.
const CHECKSUM_BYTES_PER_RETRY: usize = 100_000;
/// Resends when tidying up after a failure.
const ABORT_RETRIES: usize = 2;
/// A rate says something only after this long.
const RATE_AFTER: Duration = Duration::from_secs(1);
/// `AP_Filesystem_Sys::stat` gives this size for every file it writes only
/// when it is read.
const SYS_PLACEHOLDER_SIZE: u32 = 100_000;
const SYS_FOLDER: &str = "@SYS";
/// `errno` values, the same on every system ArduPilot runs on.
const ENOSPC: u8 = 28;
const EROFS: u8 = 30;

/// What to do with the vehicle's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOp {
    /// One folder. The only one allowed while armed.
    List {
        path: String,
    },
    /// Everything inside these folders, at any depth.
    Search {
        folders: Vec<String>,
    },
    Download {
        path: String,
    },
    Upload {
        path: String,
        data: Vec<u8>,
        /// Take the place of a file that is already there.
        /// Also covers a `.part` file left there.
        replace: bool,
    },
    Change(FileChange),
}

impl FileOp {
    pub fn allowed_while_armed(&self) -> bool {
        matches!(self, Self::List { .. })
    }

    /// For the log: without the bytes of an upload.
    pub fn describe(&self) -> String {
        match self {
            Self::List { path } => format!("list {path}"),
            Self::Search { folders } => format!("search {} folders", folders.len()),
            Self::Download { path } => format!("download {path}"),
            Self::Upload { path, data, .. } => format!("upload {path}, {} bytes", data.len()),
            Self::Change(change) => format!("{change:?}"),
        }
    }
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq)]
pub enum FileOutcome {
    Listed(Vec<VehicleFile>),
    /// The file is complete at this length.
    Downloaded {
        bytes: u32,
    },
    Changed,
    Failed {
        error: FileError,
        /// Deleted items before it failed.
        done: u32,
    },
}

impl FileOutcome {
    pub fn failed(error: FileError) -> Self {
        Self::Failed { error, done: 0 }
    }
}

/// What the caller must do after feeding a job.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub send: Vec<Packet>,
    /// Bytes to store at this offset.
    pub write: Option<(u32, Vec<u8>)>,
    pub done: Option<FileOutcome>,
}

impl Step {
    fn send(packet: Packet) -> Self {
        Self {
            send: vec![packet],
            ..Self::default()
        }
    }

    fn done(outcome: FileOutcome) -> Self {
        Self {
            done: Some(outcome),
            ..Self::default()
        }
    }

    fn fail(error: FileError) -> Self {
        Self::done(FileOutcome::failed(error))
    }
}

/// A new name for a file on the vehicle. ArduPilot's FAT cards use an old
/// code page, so only ASCII comes back as it was sent.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(' ')
        && !name.ends_with(['.', ' '])
        && name
            .bytes()
            .all(|b| (b' '..=b'~').contains(&b) && !br#"\/:*?"<>|"#.contains(&b))
}

fn check_path(path: &str) -> Result<(), FileError> {
    let whole = path.starts_with(['/', '@'])
        && !path.chars().any(char::is_control)
        && !path.split('/').any(|part| part == "." || part == "..");
    if !whole {
        return Err(FileError::BadName);
    }
    if path.len() > MAX_PATH {
        return Err(FileError::PathTooLong);
    }
    Ok(())
}

/// A path that may be changed. Folders with an `@` are not on the card:
/// writing `@PARAM/param.pck`, for one, sets parameters.
fn check_writable(path: &str) -> Result<(), FileError> {
    check_path(path)?;
    if path.trim_start_matches('/').starts_with('@') {
        return Err(FileError::ReadOnly);
    }
    if file_name(path).is_empty() {
        return Err(FileError::BadName);
    }
    Ok(())
}

fn check_new(path: &str) -> Result<(), FileError> {
    check_writable(path)?;
    if valid_name(file_name(path)) {
        Ok(())
    } else {
        Err(FileError::BadName)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

fn in_sys(path: &str) -> bool {
    path.trim_start_matches('/')
        .strip_prefix(SYS_FOLDER)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `AP_Filesystem::crc32`: the usual polynomial, but starting at 0 and
/// without the final inversion.
fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    data.iter().fold(0, |crc, byte| {
        TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8)
    })
}

fn refusal(code: NakCode) -> FileError {
    match code {
        NakCode::FileNotFound => FileError::NotFound,
        NakCode::FileExists => FileError::Exists,
        NakCode::FileProtected | NakCode::FailErrno(EROFS) => FileError::ReadOnly,
        NakCode::FailErrno(ENOSPC) => FileError::Full,
        NakCode::UnknownCommand => FileError::Unsupported,
        NakCode::NoSessionsAvailable => FileError::VehicleBusy,
        NakCode::FailErrno(code) if code != 0 => FileError::Refused { code: Some(code) },
        _ => FileError::Refused { code: None },
    }
}

/// A refusal while a file is open. "Not found" then means that the vehicle
/// closed it.
fn refusal_in_file(code: NakCode) -> FileError {
    match code {
        NakCode::FileNotFound => FileError::Refused { code: None },
        code => refusal(code),
    }
}

/// One request at a time, resent until it is answered.
#[derive(Debug)]
struct Exchange {
    pending: Packet,
    last_activity: Instant,
    retries: usize,
    limit: usize,
}

#[derive(Debug, PartialEq)]
enum Answer {
    Ack,
    Nak(NakCode),
}

enum Silence {
    Wait,
    Resend(Packet),
    GaveUp,
}

impl Exchange {
    /// `seq` is the last sequence number used.
    fn new(seq: u16, now: Instant) -> Self {
        Self {
            pending: Packet::request(seq, SESSION, Opcode::None, 0, Vec::new()),
            last_activity: now,
            retries: 0,
            limit: 0,
        }
    }

    fn ask(&mut self, opcode: Opcode, offset: u32, data: Vec<u8>, now: Instant) -> Packet {
        let seq = self.pending.seq.wrapping_add(SEQ_STEP);
        self.pending = Packet::request(seq, SESSION, opcode, offset, data);
        self.last_activity = now;
        self.retries = 0;
        self.limit = MAX_RETRIES.into();
        self.pending.clone()
    }

    fn ask_path(&mut self, opcode: Opcode, path: &str, now: Instant) -> Packet {
        self.ask(opcode, 0, path.as_bytes().to_vec(), now)
    }

    /// The answer to the pending request, if this is it.
    fn answer(&mut self, p: &Packet) -> Option<Answer> {
        if p.session != SESSION
            || p.req_opcode != self.pending.opcode
            || p.seq != self.pending.seq.wrapping_add(1)
        {
            return None;
        }
        match Opcode::from_u8(p.opcode)? {
            Opcode::Ack => Some(Answer::Ack),
            Opcode::Nak => match p.nak_code() {
                // Others use them all for now. Ask again later, as a new
                // request: this one would get the same answer.
                NakCode::NoSessionsAvailable if self.retries < self.limit => {
                    self.pending.seq = self.pending.seq.wrapping_add(SEQ_STEP);
                    None
                }
                code => Some(Answer::Nak(code)),
            },
            _ => None,
        }
    }

    /// The request may have been carried out before: its first answer can
    /// be lost.
    fn was_resent(&self) -> bool {
        self.retries > 0
    }

    fn tick(&mut self, now: Instant) -> Silence {
        if now.saturating_duration_since(self.last_activity) < REPLY_TIMEOUT {
            return Silence::Wait;
        }
        if self.retries >= self.limit {
            return Silence::GaveUp;
        }
        self.retries += 1;
        self.last_activity = now;
        Silence::Resend(self.pending.clone())
    }
}

/// Work running with one vehicle.
#[derive(Debug)]
pub struct FileJob {
    exchange: Exchange,
    work: Work,
    started: Instant,
}

#[derive(Debug)]
enum Work {
    Walk(Walk),
    Download { path: String, read: FileRead },
    Upload(Upload),
    Change(Change),
}

impl FileJob {
    /// `seq` is the sequence number of the last FTP request in this session.
    pub fn start(op: FileOp, seq: u16, now: Instant) -> Result<(Self, Packet), FileError> {
        let mut exchange = Exchange::new(seq, now);
        let (work, first) = match op {
            FileOp::List { path } => {
                check_path(&path)?;
                let walk = Walk::new(path, VecDeque::new(), false);
                let first = walk.request(&mut exchange, now);
                (Work::Walk(walk), first)
            }
            FileOp::Search { folders } => {
                for folder in &folders {
                    check_path(folder)?;
                }
                let mut folders: VecDeque<_> = folders.into_iter().map(|f| (f, 0)).collect();
                let (first, _) = folders.pop_front().ok_or(FileError::BadName)?;
                let walk = Walk::new(first, folders, true);
                let first = walk.request(&mut exchange, now);
                (Work::Walk(walk), first)
            }
            FileOp::Download { path } => {
                check_path(&path)?;
                let (read, first) =
                    FileRead::start_streaming(&path, SESSION, seq.wrapping_add(SEQ_STEP), now);
                (Work::Download { path, read }, first)
            }
            FileOp::Upload { path, data, replace } => {
                let mut upload = Upload::new(path, data, replace)?;
                let first = upload.begin(&mut exchange, now);
                (Work::Upload(upload), first)
            }
            FileOp::Change(change) => {
                let mut change = Change::new(change)?;
                let first = change.request(&mut exchange, now).ok_or(FileError::BadName)?;
                (Work::Change(change), first)
            }
        };
        Ok((
            Self {
                exchange,
                work,
                started: now,
            },
            first,
        ))
    }

    pub fn on_packet(&mut self, p: &Packet, now: Instant) -> Step {
        if let Work::Download { read, .. } = &mut self.work {
            let step = read.on_packet(p, now);
            return download_step(read, step);
        }
        let Some(answer) = self.exchange.answer(p) else {
            return Step::default();
        };
        match &mut self.work {
            Work::Walk(walk) => walk.on_answer(&answer, p, &mut self.exchange, now),
            Work::Upload(upload) => upload.on_answer(&answer, p, &mut self.exchange, now),
            Work::Change(change) => change.on_answer(&answer, &mut self.exchange, now),
            Work::Download { .. } => Step::default(),
        }
    }

    pub fn tick(&mut self, now: Instant) -> Step {
        if let Work::Download { read, .. } = &mut self.work {
            let step = read.tick(now);
            return download_step(read, step);
        }
        match self.exchange.tick(now) {
            Silence::Wait => Step::default(),
            Silence::Resend(packet) => Step::send(packet),
            Silence::GaveUp => match &mut self.work {
                Work::Upload(upload) => upload.on_silence(&mut self.exchange, now),
                Work::Change(change) => Step::done(change.failed(FileError::TimedOut)),
                Work::Walk(_) | Work::Download { .. } => Step::fail(FileError::TimedOut),
            },
        }
    }

    /// Ends the job early. An upload tidies up first, and one that is just
    /// taking the place of the old file finishes that: stopping between the
    /// two would leave the vehicle with neither.
    pub fn stop(&mut self, error: FileError, now: Instant) -> Step {
        match &mut self.work {
            Work::Walk(_) => Step::fail(error),
            Work::Change(change) => Step::done(change.failed(error)),
            Work::Download { read, .. } => Step {
                send: vec![read.close_request()],
                ..Step::fail(error)
            },
            Work::Upload(upload) => upload.stop(error, &mut self.exchange, now),
        }
    }

    /// How the job ends when its link is gone. An upload that was taking the
    /// place of the old file says where the new one is.
    pub fn lost(&self) -> FileOutcome {
        match &self.work {
            Work::Upload(upload) if upload.swapping() => FileOutcome::failed(upload.not_in_place()),
            Work::Change(change) => change.failed(FileError::LinkLost),
            _ => FileOutcome::failed(FileError::LinkLost),
        }
    }

    pub fn allowed_while_armed(&self) -> bool {
        matches!(&self.work, Work::Walk(walk) if !walk.recursive)
    }

    /// The highest sequence number used, also by a closing request.
    pub fn last_seq(&self) -> u16 {
        match &self.work {
            Work::Download { read, .. } => read.last_seq().wrapping_add(SEQ_STEP),
            _ => self.exchange.pending.seq,
        }
    }

    pub fn progress(&self, now: Instant) -> FileTransfer {
        let (task, path, done, total) = match &self.work {
            Work::Walk(walk) => (
                if walk.recursive {
                    FileTask::Search
                } else {
                    FileTask::List
                },
                walk.folder.clone(),
                walk.found.len() as u32,
                None,
            ),
            Work::Download { path, read } => (
                FileTask::Download,
                path.clone(),
                read.received(),
                read.expected_len().filter(|_| !in_sys(path)),
            ),
            Work::Upload(upload) => (
                FileTask::Upload,
                upload.path.clone(),
                upload.acked as u32,
                Some(upload.data.len() as u32),
            ),
            Work::Change(change) => (
                FileTask::Change,
                change.current(),
                change.done,
                Some(change.len()),
            ),
        };
        let elapsed = now.saturating_duration_since(self.started);
        let transfer = matches!(task, FileTask::Download | FileTask::Upload);
        FileTransfer {
            task,
            path,
            done,
            total,
            bytes_per_s: (transfer && elapsed >= RATE_AFTER).then_some(done as f32 / elapsed.as_secs_f32()),
        }
    }
}

fn download_step(read: &FileRead, step: ftp::Step) -> Step {
    let mut send = step.send;
    let done = step.done.map(|result| match result {
        Ok(_) => FileOutcome::Downloaded {
            bytes: read.received(),
        },
        Err(error) => {
            // A file that opened is still open.
            if !matches!(
                error,
                FtpError::Nak {
                    request: Opcode::OpenFileRO,
                    ..
                }
            ) {
                send.push(read.close_request());
            }
            FileOutcome::failed(match error {
                FtpError::Nak {
                    request: Opcode::OpenFileRO,
                    code,
                } => refusal(code),
                FtpError::Nak { code, .. } => refusal_in_file(code),
                FtpError::TimedOut { .. } => FileError::TimedOut,
                FtpError::TooLarge => FileError::TooLarge,
            })
        }
    });
    Step {
        send,
        write: step.write,
        done,
    }
}

/// Reads a folder, or several with everything inside.
#[derive(Debug)]
struct Walk {
    folder: String,
    depth: usize,
    /// Still to read, with their depth.
    folders: VecDeque<(String, usize)>,
    recursive: bool,
    /// Entries of this folder heard so far.
    entries: u32,
    with_time: bool,
    found: Vec<VehicleFile>,
}

impl Walk {
    fn new(folder: String, folders: VecDeque<(String, usize)>, recursive: bool) -> Self {
        Self {
            folder,
            depth: 0,
            folders,
            recursive,
            entries: 0,
            with_time: true,
            found: Vec::new(),
        }
    }

    fn request(&self, exchange: &mut Exchange, now: Instant) -> Packet {
        let opcode = if self.with_time {
            Opcode::ListDirectoryWithTime
        } else {
            Opcode::ListDirectory
        };
        exchange.ask(opcode, self.entries, self.folder.as_bytes().to_vec(), now)
    }

    fn on_answer(&mut self, answer: &Answer, p: &Packet, exchange: &mut Exchange, now: Instant) -> Step {
        match answer {
            Answer::Ack => {
                let before = self.entries;
                self.read(&p.data);
                if self.found.len() > MAX_ENTRIES {
                    return Step::fail(FileError::TooMany);
                }
                if self.entries == before {
                    return self.next_folder(exchange, now);
                }
            }
            Answer::Nak(NakCode::EndOfFile) => return self.next_folder(exchange, now),
            Answer::Nak(NakCode::Fail | NakCode::UnknownCommand) if self.with_time => {
                self.with_time = false;
            }
            Answer::Nak(code) => return Step::fail(refusal(*code)),
        }
        Step::send(self.request(exchange, now))
    }

    fn read(&mut self, data: &[u8]) {
        for entry in data.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            self.entries += 1;
            let text = String::from_utf8_lossy(&entry[1..]);
            let mut fields = text.split('\t');
            let name = fields.next().unwrap_or_default();
            let is_dir = match entry[0] {
                b'F' => false,
                b'D' => true,
                _ => continue,
            };
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let mut number = || fields.next().and_then(|f| f.parse::<u32>().ok());
            let (size, time) = (number(), number());
            self.found.push(VehicleFile {
                name: name.to_owned(),
                path: join(&self.folder, name),
                is_dir,
                size_bytes: size
                    .filter(|size| !is_dir && !(in_sys(&self.folder) && *size == SYS_PLACEHOLDER_SIZE)),
                modified_utc_s: time.and_then(known_time),
            });
        }
    }

    fn next_folder(&mut self, exchange: &mut Exchange, now: Instant) -> Step {
        if self.recursive {
            let inside = format!("{}/", self.folder.trim_end_matches('/'));
            let children = self
                .found
                .iter()
                .rev()
                .take_while(|f| f.path.strip_prefix(&inside).is_some_and(|n| !n.contains('/')))
                .filter(|f| f.is_dir)
                .map(|f| (f.path.clone(), self.depth + 1));
            self.folders.extend(children);
        }
        let Some((folder, depth)) = self.folders.pop_front() else {
            return Step::done(FileOutcome::Listed(std::mem::take(&mut self.found)));
        };
        if depth > MAX_DEPTH {
            return Step::fail(FileError::TooMany);
        }
        if let Err(error) = check_path(&folder) {
            return Step::fail(error);
        }
        self.folder = folder;
        self.depth = depth;
        self.entries = 0;
        Step::send(self.request(exchange, now))
    }
}

/// Stores a file on the vehicle, see the module docs.
#[derive(Debug)]
struct Upload {
    path: String,
    /// The name it has until it is complete.
    part: String,
    data: Vec<u8>,
    replace: bool,
    /// Bytes the vehicle has.
    acked: usize,
    stage: UploadStage,
    /// Our session was closed once because a file was still open in it.
    freed: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum UploadStage {
    /// Opens the real name to see whether it is taken.
    Looking,
    /// The same for the `.part` name, which creating the file would empty.
    LookingAtPart,
    Creating,
    /// Closes a file left open in our session, then starts over.
    FreeingSession,
    Writing,
    Closing,
    Checking,
    RemovingOld,
    Renaming,
    /// Closes the file, then removes it if asked to, then fails.
    Abandoning {
        error: FileError,
        remove: bool,
    },
    /// Removes the unfinished file, then fails.
    Discarding {
        error: FileError,
    },
}

impl Upload {
    fn new(path: String, data: Vec<u8>, replace: bool) -> Result<Self, FileError> {
        check_new(&path)?;
        let part = format!("{path}{PART}");
        if part.len() + 1 + path.len() >= MAX_DATA {
            return Err(FileError::PathTooLong);
        }
        if data.len() > MAX_UPLOAD {
            return Err(FileError::TooLarge);
        }
        Ok(Self {
            path,
            part,
            data,
            replace,
            acked: 0,
            stage: UploadStage::Looking,
            freed: false,
        })
    }

    fn begin(&mut self, exchange: &mut Exchange, now: Instant) -> Packet {
        if self.replace {
            self.create(exchange, now)
        } else {
            self.stage = UploadStage::Looking;
            exchange.ask_path(Opcode::OpenFileRO, &self.path, now)
        }
    }

    fn create(&mut self, exchange: &mut Exchange, now: Instant) -> Packet {
        self.stage = UploadStage::Creating;
        exchange.ask_path(Opcode::CreateFile, &self.part, now)
    }

    fn on_answer(&mut self, answer: &Answer, p: &Packet, exchange: &mut Exchange, now: Instant) -> Step {
        use UploadStage as S;
        match (self.stage.clone(), answer) {
            (S::Looking | S::LookingAtPart, Answer::Ack) => {
                self.abandon(FileError::Exists, false, exchange, now)
            }
            (S::Looking, Answer::Nak(NakCode::FileNotFound)) => {
                self.stage = S::LookingAtPart;
                Step::send(exchange.ask_path(Opcode::OpenFileRO, &self.part, now))
            }
            (S::LookingAtPart, Answer::Nak(NakCode::FileNotFound)) => Step::send(self.create(exchange, now)),
            (S::Looking | S::LookingAtPart | S::Creating, Answer::Nak(NakCode::Fail)) if !self.freed => {
                self.freed = true;
                self.stage = S::FreeingSession;
                Step::send(exchange.ask(Opcode::TerminateSession, 0, Vec::new(), now))
            }
            (S::Looking | S::LookingAtPart | S::Creating, Answer::Nak(code)) => Step::fail(refusal(*code)),
            (S::FreeingSession, _) => Step::send(self.begin(exchange, now)),
            (S::Creating, Answer::Ack) => self.write_next(exchange, now),
            (S::Writing, Answer::Ack) => {
                self.acked = self.data.len().min(self.acked + MAX_DATA);
                self.write_next(exchange, now)
            }
            (S::Writing, Answer::Nak(code)) => self.abandon(refusal_in_file(*code), true, exchange, now),
            (S::Closing, Answer::Ack) => {
                self.stage = S::Checking;
                let check = exchange.ask_path(Opcode::CalcFileCRC32, &self.part, now);
                exchange.limit += self.data.len() / CHECKSUM_BYTES_PER_RETRY;
                Step::send(check)
            }
            (S::Closing | S::Checking, Answer::Nak(code)) => self.discard(refusal(*code), exchange, now),
            (S::Checking, Answer::Ack) => {
                let theirs = p.data.first_chunk::<4>().map(|bytes| u32::from_le_bytes(*bytes));
                if theirs != Some(crc32(&self.data)) {
                    return self.discard(FileError::Damaged, exchange, now);
                }
                if !self.replace {
                    return self.rename(exchange, now);
                }
                self.stage = S::RemovingOld;
                Step::send(exchange.ask_path(Opcode::RemoveFile, &self.path, now))
            }
            (S::RemovingOld, Answer::Ack | Answer::Nak(NakCode::FileNotFound)) => self.rename(exchange, now),
            (S::RemovingOld, Answer::Nak(code)) => self.discard(refusal(*code), exchange, now),
            (S::Renaming, Answer::Ack) => Step::done(FileOutcome::Changed),
            (S::Renaming, Answer::Nak(NakCode::FileNotFound)) if exchange.was_resent() => {
                Step::done(FileOutcome::Changed)
            }
            (S::Renaming, Answer::Nak(_)) if self.replace => Step::fail(self.not_in_place()),
            (S::Renaming, Answer::Nak(code)) => self.discard(refusal(*code), exchange, now),
            (S::Abandoning { error, remove: true }, _) => self.discard(error, exchange, now),
            (S::Abandoning { error, .. } | S::Discarding { error }, _) => Step::fail(error),
        }
    }

    fn on_silence(&mut self, exchange: &mut Exchange, now: Instant) -> Step {
        match self.stage.clone() {
            UploadStage::Abandoning { error, remove: true } => self.discard(error, exchange, now),
            UploadStage::Abandoning { error, .. } | UploadStage::Discarding { error } => Step::fail(error),
            _ if self.swapping() => Step::fail(self.not_in_place()),
            _ => Step::fail(FileError::TimedOut),
        }
    }

    fn write_next(&mut self, exchange: &mut Exchange, now: Instant) -> Step {
        let rest = &self.data[self.acked..];
        if rest.is_empty() {
            self.stage = UploadStage::Closing;
            return Step::send(exchange.ask(Opcode::TerminateSession, 0, Vec::new(), now));
        }
        self.stage = UploadStage::Writing;
        let chunk = rest[..rest.len().min(MAX_DATA)].to_vec();
        Step::send(exchange.ask(Opcode::WriteFile, self.acked as u32, chunk, now))
    }

    fn rename(&mut self, exchange: &mut Exchange, now: Instant) -> Step {
        self.stage = UploadStage::Renaming;
        Step::send(exchange.ask(Opcode::Rename, 0, rename_data(&self.part, &self.path), now))
    }

    /// The new file is whole, the old one may be gone, and the new one may
    /// not have its name yet.
    fn swapping(&self) -> bool {
        self.replace && matches!(self.stage, UploadStage::RemovingOld | UploadStage::Renaming)
    }

    fn not_in_place(&self) -> FileError {
        FileError::NotInPlace {
            name: file_name(&self.part).to_owned(),
        }
    }

    fn abandon(&mut self, error: FileError, remove: bool, exchange: &mut Exchange, now: Instant) -> Step {
        self.stage = UploadStage::Abandoning { error, remove };
        let close = exchange.ask(Opcode::TerminateSession, 0, Vec::new(), now);
        exchange.limit = ABORT_RETRIES;
        Step::send(close)
    }

    fn discard(&mut self, error: FileError, exchange: &mut Exchange, now: Instant) -> Step {
        self.stage = UploadStage::Discarding { error };
        let remove = exchange.ask_path(Opcode::RemoveFile, &self.part, now);
        exchange.limit = ABORT_RETRIES;
        Step::send(remove)
    }

    fn stop(&mut self, error: FileError, exchange: &mut Exchange, now: Instant) -> Step {
        use UploadStage as S;
        // Nothing is deleted on an armed vehicle, not even this.
        let remove = error != FileError::Armed;
        match &mut self.stage {
            S::Abandoning { remove: planned, .. } => {
                *planned &= remove;
                Step::default()
            }
            S::RemovingOld | S::Renaming => Step::default(),
            S::Discarding { .. } if remove => Step::default(),
            S::Discarding { .. } => Step::fail(error),
            S::Looking | S::LookingAtPart | S::FreeingSession => self.abandon(error, false, exchange, now),
            S::Creating | S::Writing | S::Closing | S::Checking => self.abandon(error, remove, exchange, now),
        }
    }
}

/// `old\0new`.
fn rename_data(from: &str, to: &str) -> Vec<u8> {
    [from.as_bytes(), &[0], to.as_bytes()].concat()
}

/// Deletes, renames or makes folders.
#[derive(Debug)]
struct Change {
    change: FileChange,
    done: u32,
    stage: ChangeStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeStage {
    /// Opens the new name to see whether it is taken.
    Looking,
    /// It is: closes it again, then fails.
    Taken,
    Doing,
}

impl Change {
    fn new(mut change: FileChange) -> Result<Self, FileError> {
        let mut stage = ChangeStage::Doing;
        match &mut change {
            FileChange::Remove { items } => {
                for item in items.iter() {
                    check_writable(&item.path)?;
                }
                items.sort_by_key(|i| (i.is_dir, std::cmp::Reverse(i.path.matches('/').count())));
            }
            FileChange::CreateFolder { path } => check_new(path)?,
            FileChange::Rename { from, to } => {
                check_writable(from)?;
                check_new(to)?;
                // ArduPilot puts a zero into the last byte.
                if from.len() + 1 + to.len() >= MAX_DATA {
                    return Err(FileError::PathTooLong);
                }
                // On a FAT card "a.txt" and "A.txt" are the same file.
                if !from.eq_ignore_ascii_case(to) {
                    stage = ChangeStage::Looking;
                }
            }
        }
        Ok(Self {
            change,
            done: 0,
            stage,
        })
    }

    fn len(&self) -> u32 {
        match &self.change {
            FileChange::Remove { items } => items.len() as u32,
            FileChange::CreateFolder { .. } | FileChange::Rename { .. } => 1,
        }
    }

    fn current(&self) -> String {
        match &self.change {
            FileChange::Remove { items } => items
                .get(self.done as usize)
                .or(items.last())
                .map_or_else(String::new, |i| i.path.clone()),
            FileChange::CreateFolder { path } => path.clone(),
            FileChange::Rename { from, .. } => from.clone(),
        }
    }

    fn failed(&self, error: FileError) -> FileOutcome {
        FileOutcome::Failed {
            error,
            done: self.done,
        }
    }

    /// The next request; `None` when everything is done.
    fn request(&mut self, exchange: &mut Exchange, now: Instant) -> Option<Packet> {
        if self.done >= self.len() {
            return None;
        }
        Some(match &self.change {
            FileChange::Remove { items } => {
                let FileRemoval { path, is_dir } = items.get(self.done as usize)?;
                let opcode = if *is_dir {
                    Opcode::RemoveDirectory
                } else {
                    Opcode::RemoveFile
                };
                exchange.ask_path(opcode, path, now)
            }
            FileChange::CreateFolder { path } => exchange.ask_path(Opcode::CreateDirectory, path, now),
            FileChange::Rename { to, .. } if self.stage == ChangeStage::Looking => {
                exchange.ask_path(Opcode::OpenFileRO, to, now)
            }
            FileChange::Rename { from, to } => exchange.ask(Opcode::Rename, 0, rename_data(from, to), now),
        })
    }

    fn on_answer(&mut self, answer: &Answer, exchange: &mut Exchange, now: Instant) -> Step {
        match (self.stage, answer) {
            (ChangeStage::Taken, _) => return Step::done(self.failed(FileError::Exists)),
            (ChangeStage::Looking, Answer::Ack) => {
                self.stage = ChangeStage::Taken;
                return Step::send(exchange.ask(Opcode::TerminateSession, 0, Vec::new(), now));
            }
            (ChangeStage::Looking, Answer::Nak(NakCode::FileNotFound)) => self.stage = ChangeStage::Doing,
            (ChangeStage::Looking, Answer::Nak(code)) => return Step::done(self.failed(refusal(*code))),
            (ChangeStage::Doing, Answer::Nak(code)) if !self.already_done(*code, exchange.was_resent()) => {
                return Step::done(self.failed(refusal(*code)));
            }
            (ChangeStage::Doing, _) => self.done += 1,
        }
        match self.request(exchange, now) {
            Some(packet) => Step::send(packet),
            None => Step::done(FileOutcome::Changed),
        }
    }

    /// The refusal only says that the vehicle is as it should be: the file is
    /// gone, or an earlier try got through and its answer was lost.
    fn already_done(&self, code: NakCode, resent: bool) -> bool {
        match self.change {
            FileChange::Remove { .. } => code == NakCode::FileNotFound,
            FileChange::CreateFolder { .. } => resent && code == NakCode::FileExists,
            FileChange::Rename { .. } => resent && code == NakCode::FileNotFound,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
