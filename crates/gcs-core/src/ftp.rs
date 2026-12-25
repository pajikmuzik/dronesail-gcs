//! MAVLink FTP (<https://mavlink.io/en/services/ftp.html>): its packets, and
//! a client that reads one file from the vehicle, as a pure state machine fed
//! with `FILE_TRANSFER_PROTOCOL` payloads and clock ticks. Folders, uploads
//! and deleting are in [`crate::file_transfer`].
//!
//! **Packets.** Every `FILE_TRANSFER_PROTOCOL.payload` starts with a 12-byte
//! header: `seq` (u16 LE), `session`, `opcode`, `size`, `req_opcode`,
//! `burst_complete`, a pad byte and `offset` (u32 LE); up to 239 data bytes
//! follow. A reply carries `Ack` or `Nak` as its opcode, the request's opcode
//! as `req_opcode` and `seq + 1` as its sequence number. A `Nak` carries the
//! error code in its first data byte.
//!
//! **Reading** (as ArduPilot answers it, `libraries/GCS_MAVLink/GCS_FTP.cpp`,
//! d0846bf):
//! 1. `OpenFileRO(path)` → `Ack` with the file size (u32). For virtual files
//!    such as `@PARAM/param.pck` the size is only an estimate.
//! 2. `BurstReadFile(offset)` → a stream of `Ack`s with consecutive data. The
//!    last one of a burst has `burst_complete` set; the end of the file is a
//!    `Nak(EOF)` whose offset is the file length. ArduPilot stops a burst
//!    early when its link buffer is full, without telling us.
//! 3. Holes left by lost packets are read with `ReadFile(offset, size)`.
//! 4. `TerminateSession` closes the file.
//!
//! The session number is the client's choice; ArduPilot keys sessions by
//! (sysid, compid, channel, session) and refuses to open a second file in a
//! session that still has one open, which `ResetSessions` clears.
//!
//! **Retries.** A request that goes unanswered is resent with the *same*
//! sequence number: ArduPilot then resends its last reply instead of doing the
//! work again. Each new request jumps [`SEQ_STEP`] ahead, so it can never be
//! mistaken for a retry of an earlier one (ArduPilot treats a request whose
//! `seq + 1` equals its last reply's `seq` as a retry, and a burst reply
//! sequence runs up to 2000 past its request).

use std::time::{Duration, Instant};

use gcs_proto::dialect::{FILE_TRANSFER_PROTOCOL_DATA, MavMessage};

use crate::ranges::Ranges;

/// Length of `FILE_TRANSFER_PROTOCOL.payload`.
pub const PAYLOAD_LEN: usize = 251;
const HEADER_LEN: usize = 12;
/// Data bytes in one packet.
pub const MAX_DATA: usize = PAYLOAD_LEN - HEADER_LEN;
/// Sequence number gap between two different requests (see the module docs).
pub const SEQ_STEP: u16 = 4096;
/// Silence after which a request is resent, or a stalled burst restarted.
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(1000);
/// Resends of one request before the read gives up.
pub const MAX_RETRIES: u8 = 5;
/// Resends of `OpenFileRO`. Fewer, so a vehicle without FTP is detected
/// quickly and the caller can fall back.
pub const OPEN_RETRIES: u8 = 2;
/// Files larger than this are refused (protects against bad offsets).
pub const MAX_FILE_LEN: u32 = 4 * 1024 * 1024;

/// `errno` values, the same on every system ArduPilot runs on.
const ENOENT: u8 = 2;
const EEXIST: u8 = 17;

/// `MAV_FTP_OPCODE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Opcode {
    None = 0,
    TerminateSession = 1,
    ResetSessions = 2,
    ListDirectory = 3,
    OpenFileRO = 4,
    ReadFile = 5,
    CreateFile = 6,
    WriteFile = 7,
    RemoveFile = 8,
    CreateDirectory = 9,
    RemoveDirectory = 10,
    Rename = 13,
    CalcFileCRC32 = 14,
    BurstReadFile = 15,
    /// Newer firmware only.
    ListDirectoryWithTime = 16,
    Ack = 128,
    Nak = 129,
}

impl Opcode {
    pub(crate) fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::None,
            1 => Self::TerminateSession,
            2 => Self::ResetSessions,
            3 => Self::ListDirectory,
            4 => Self::OpenFileRO,
            5 => Self::ReadFile,
            6 => Self::CreateFile,
            7 => Self::WriteFile,
            8 => Self::RemoveFile,
            9 => Self::CreateDirectory,
            10 => Self::RemoveDirectory,
            13 => Self::Rename,
            14 => Self::CalcFileCRC32,
            15 => Self::BurstReadFile,
            16 => Self::ListDirectoryWithTime,
            128 => Self::Ack,
            129 => Self::Nak,
            _ => return None,
        })
    }
}

/// `MAV_FTP_ERR`, the first data byte of a `Nak`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NakCode {
    Fail,
    /// With the vehicle's `errno`, 0 if it sent none.
    FailErrno(u8),
    InvalidDataSize,
    InvalidSession,
    NoSessionsAvailable,
    EndOfFile,
    UnknownCommand,
    FileExists,
    FileProtected,
    FileNotFound,
    Other(u8),
}

impl NakCode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Fail,
            2 => Self::FailErrno(0),
            3 => Self::InvalidDataSize,
            4 => Self::InvalidSession,
            5 => Self::NoSessionsAvailable,
            6 => Self::EndOfFile,
            7 => Self::UnknownCommand,
            8 => Self::FileExists,
            9 => Self::FileProtected,
            10 => Self::FileNotFound,
            other => Self::Other(other),
        }
    }
}

/// One decoded FTP payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub seq: u16,
    pub session: u8,
    /// Raw opcode; see [`Opcode`].
    pub opcode: u8,
    pub req_opcode: u8,
    pub burst_complete: bool,
    pub offset: u32,
    /// The `size` bytes of data.
    pub data: Vec<u8>,
}

impl Packet {
    pub fn request(seq: u16, session: u8, opcode: Opcode, offset: u32, data: Vec<u8>) -> Self {
        Self {
            seq,
            session,
            opcode: opcode as u8,
            req_opcode: 0,
            burst_complete: false,
            offset,
            data,
        }
    }

    pub fn encode(&self) -> [u8; PAYLOAD_LEN] {
        let mut p = [0u8; PAYLOAD_LEN];
        let len = self.data.len().min(MAX_DATA);
        p[0..2].copy_from_slice(&self.seq.to_le_bytes());
        p[2] = self.session;
        p[3] = self.opcode;
        p[4] = len as u8;
        p[5] = self.req_opcode;
        p[6] = u8::from(self.burst_complete);
        p[8..12].copy_from_slice(&self.offset.to_le_bytes());
        p[HEADER_LEN..HEADER_LEN + len].copy_from_slice(&self.data[..len]);
        p
    }

    pub fn decode(p: &[u8; PAYLOAD_LEN]) -> Self {
        let size = usize::from(p[4]).min(MAX_DATA);
        Self {
            seq: u16::from_le_bytes([p[0], p[1]]),
            session: p[2],
            opcode: p[3],
            req_opcode: p[5],
            burst_complete: p[6] != 0,
            offset: u32::from_le_bytes([p[8], p[9], p[10], p[11]]),
            data: p[HEADER_LEN..HEADER_LEN + size].to_vec(),
        }
    }

    pub(crate) fn nak_code(&self) -> NakCode {
        match NakCode::from_u8(self.data.first().copied().unwrap_or(0)) {
            // Older firmware sends these two as plain numbers.
            NakCode::FailErrno(_) => match self.data.get(1).copied().unwrap_or(0) {
                ENOENT => NakCode::FileNotFound,
                EEXIST => NakCode::FileExists,
                errno => NakCode::FailErrno(errno),
            },
            code => code,
        }
    }

    /// Wraps the packet for a target component.
    pub fn to_message(&self, target: (u8, u8)) -> MavMessage {
        MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
            target_network: 0,
            target_system: target.0,
            target_component: target.1,
            payload: self.encode(),
        })
    }
}

/// Why a read failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpError {
    /// The vehicle refused a request.
    Nak { request: Opcode, code: NakCode },
    /// The vehicle stopped answering.
    TimedOut { stage: ReadStage },
    /// The file is larger than [`MAX_FILE_LEN`] (kept in memory), or than
    /// an offset can say.
    TooLarge,
}

/// Where a read is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStage {
    Opening,
    Resetting,
    Bursting,
    FillingGaps,
    Terminating,
}

/// What the caller must do after feeding the read.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub send: Vec<Packet>,
    /// Bytes to store at this offset, from a read started with
    /// [`FileRead::start_streaming`].
    pub write: Option<(u32, Vec<u8>)>,
    /// `Some` once the read ended: the file, or why it failed.
    pub done: Option<Result<Vec<u8>, FtpError>>,
}

/// Reads one file from the vehicle.
#[derive(Debug)]
pub struct FileRead {
    path: String,
    session: u8,
    stage: ReadStage,
    /// The request waiting for its answer; resent unchanged on a timeout.
    pending: Packet,
    last_activity: Instant,
    retries: u8,
    reset_tried: bool,
    /// The vehicle's size from the open reply (an estimate for virtual files).
    size_hint: Option<u32>,
    eof: Option<u32>,
    data: Vec<u8>,
    /// Hands the bytes over instead of keeping them.
    streaming: bool,
    have: Ranges,
}

impl FileRead {
    /// Starts reading `path`; send the returned packet.
    pub fn start(path: &str, session: u8, now: Instant) -> (Self, Packet) {
        let open = open_request(0, session, path);
        let read = Self {
            path: path.to_owned(),
            session,
            stage: ReadStage::Opening,
            pending: open.clone(),
            last_activity: now,
            retries: 0,
            reset_tried: false,
            size_hint: None,
            eof: None,
            data: Vec::new(),
            streaming: false,
            have: Ranges::default(),
        };
        (read, open)
    }

    /// Like [`Self::start`], for a file of any size: its bytes come in
    /// [`Step::write`], in any order, and the result is empty. The session
    /// is one that is used again and again, so the caller says which sequence
    /// number is next.
    pub fn start_streaming(path: &str, session: u8, seq: u16, now: Instant) -> (Self, Packet) {
        let open = open_request(seq, session, path);
        let read = Self {
            streaming: true,
            pending: open.clone(),
            ..Self::start(path, session, now).0
        };
        (read, open)
    }

    /// Closes the file on the vehicle, for a read that is given up.
    pub fn close_request(&self) -> Packet {
        Packet::request(
            self.next_seq(),
            self.session,
            Opcode::TerminateSession,
            0,
            Vec::new(),
        )
    }

    /// The sequence number of the latest request.
    pub(crate) fn last_seq(&self) -> u16 {
        self.pending.seq
    }

    pub fn stage(&self) -> ReadStage {
        self.stage
    }

    /// Bytes received so far.
    pub fn received(&self) -> u32 {
        self.have.total()
    }

    /// The file length if known, else the vehicle's estimate.
    pub fn expected_len(&self) -> Option<u32> {
        self.eof.or(self.size_hint)
    }

    /// A reply from the vehicle. Replies for another session, and requests
    /// (other GCSes talking to the vehicle), are ignored.
    pub fn on_packet(&mut self, p: &Packet, now: Instant) -> Step {
        if p.session != self.session {
            return Step::default();
        }
        let ack = match Opcode::from_u8(p.opcode) {
            Some(Opcode::Ack) => true,
            Some(Opcode::Nak) => false,
            _ => return Step::default(),
        };
        let Some(req) = Opcode::from_u8(p.req_opcode) else {
            return Step::default();
        };
        // Burst data carries later sequence numbers; everything else must
        // answer the request we are waiting for.
        let burst_data = req == Opcode::BurstReadFile && self.stage == ReadStage::Bursting;
        if !burst_data && (req as u8 != self.pending.opcode || p.seq != self.pending.seq.wrapping_add(1)) {
            return Step::default();
        }
        self.last_activity = now;
        self.retries = 0;
        match (self.stage, req) {
            (ReadStage::Opening, Opcode::OpenFileRO) => self.on_open(ack, p),
            (ReadStage::Resetting, Opcode::ResetSessions | Opcode::TerminateSession) => {
                self.stage = ReadStage::Opening;
                let open = open_request(self.next_seq(), self.session, &self.path);
                self.send(open)
            }
            (ReadStage::Bursting, Opcode::BurstReadFile) => self.on_burst(ack, p),
            (ReadStage::FillingGaps, Opcode::ReadFile) => self.on_read(ack, p),
            (ReadStage::Terminating, Opcode::TerminateSession) => self.finish(),
            _ => Step::default(),
        }
    }

    /// Resends or restarts after silence; gives up after too many tries.
    pub fn tick(&mut self, now: Instant) -> Step {
        if now.duration_since(self.last_activity) < REPLY_TIMEOUT {
            return Step::default();
        }
        self.last_activity = now;
        self.retries += 1;
        let limit = if self.stage == ReadStage::Opening && !self.streaming {
            OPEN_RETRIES
        } else {
            MAX_RETRIES
        };
        if self.retries > limit {
            return match self.stage {
                // The file is complete; a lost close only leaves the session
                // open until ArduPilot's idle timeout closes it.
                ReadStage::Terminating => self.finish(),
                stage => Step {
                    done: Some(Err(FtpError::TimedOut { stage })),
                    ..Step::default()
                },
            };
        }
        if self.stage == ReadStage::Bursting {
            // The burst stalled. Ask for a new one after the highest byte;
            // holes before it are filled at the end.
            let burst = self.burst_request(self.have.end());
            return Step {
                send: vec![burst],
                ..Step::default()
            };
        }
        Step {
            send: vec![self.pending.clone()],
            ..Step::default()
        }
    }

    fn on_open(&mut self, ack: bool, p: &Packet) -> Step {
        if !ack {
            let code = p.nak_code();
            // A session we left open earlier (or one ArduPilot still thinks
            // is busy) refuses a new open: reset our sessions once. A file
            // read must not end the parameter download beside it, so it
            // closes only its own.
            if matches!(code, NakCode::Fail | NakCode::NoSessionsAvailable) && !self.reset_tried {
                self.reset_tried = true;
                self.stage = ReadStage::Resetting;
                let reset = Packet::request(
                    self.next_seq(),
                    self.session,
                    if self.streaming {
                        Opcode::TerminateSession
                    } else {
                        Opcode::ResetSessions
                    },
                    0,
                    Vec::new(),
                );
                return self.send(reset);
            }
            return fail(Opcode::OpenFileRO, code);
        }
        if let Some(bytes) = p.data.get(0..4) {
            self.size_hint = Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
        }
        self.stage = ReadStage::Bursting;
        let burst = self.burst_request(0);
        self.send(burst)
    }

    fn on_burst(&mut self, ack: bool, p: &Packet) -> Step {
        if !ack {
            return match p.nak_code() {
                NakCode::EndOfFile => {
                    self.eof = Some(p.offset.max(self.have.end()));
                    self.next_gap_or_close()
                }
                code => fail(Opcode::BurstReadFile, code),
            };
        }
        let write = match self.store(p.offset, &p.data) {
            Ok(write) => write,
            Err(e) => {
                return Step {
                    done: Some(Err(e)),
                    ..Step::default()
                };
            }
        };
        let step = if p.burst_complete {
            // More to come: the burst hit ArduPilot's packet limit.
            let burst = self.burst_request(self.have.end());
            self.send(burst)
        } else {
            Step::default()
        };
        Step { write, ..step }
    }

    fn on_read(&mut self, ack: bool, p: &Packet) -> Step {
        let mut write = None;
        if ack {
            write = match self.store(p.offset, &p.data) {
                Ok(write) => write,
                Err(e) => {
                    return Step {
                        done: Some(Err(e)),
                        ..Step::default()
                    };
                }
            };
        } else if p.nak_code() == NakCode::EndOfFile {
            if self.pending.offset < self.have.end() {
                // End of file inside a hole, below bytes we already hold: the
                // file changed under us. Zero-filling the hole would corrupt
                // it (param.pck reads zeros as padding and would drop
                // entries), so fail and let the caller fall back.
                return fail(Opcode::ReadFile, NakCode::EndOfFile);
            }
            // The file is shorter than we thought.
            self.eof = Some(self.pending.offset);
        } else {
            return fail(Opcode::ReadFile, p.nak_code());
        }
        Step {
            write,
            ..self.next_gap_or_close()
        }
    }

    fn next_gap_or_close(&mut self) -> Step {
        let eof = self.eof.unwrap_or(0);
        if let Some((start, end)) = self.have.first_gap(eof) {
            self.stage = ReadStage::FillingGaps;
            let len = (end - start).min(MAX_DATA as u32) as usize;
            // ReadFile reads as many bytes as its `size` field says; ArduPilot
            // ignores the data bytes, so zeros of that length set the size.
            let read = Packet::request(
                self.next_seq(),
                self.session,
                Opcode::ReadFile,
                start,
                vec![0; len],
            );
            return self.send(read);
        }
        self.stage = ReadStage::Terminating;
        let close = Packet::request(
            self.next_seq(),
            self.session,
            Opcode::TerminateSession,
            0,
            Vec::new(),
        );
        self.send(close)
    }

    fn finish(&mut self) -> Step {
        let mut data = std::mem::take(&mut self.data);
        if !self.streaming {
            data.resize(self.eof.unwrap_or_else(|| self.have.end()) as usize, 0);
        }
        Step {
            done: Some(Ok(data)),
            ..Step::default()
        }
    }

    /// Keeps the bytes, or returns them to be stored by the caller.
    fn store(&mut self, offset: u32, bytes: &[u8]) -> Result<Option<(u32, Vec<u8>)>, FtpError> {
        let limit = if self.streaming { u32::MAX } else { MAX_FILE_LEN };
        let end = offset
            .checked_add(bytes.len() as u32)
            .filter(|e| *e <= limit)
            .ok_or(FtpError::TooLarge)?;
        self.have.insert(offset, end);
        if self.streaming {
            return Ok(Some((offset, bytes.to_vec())));
        }
        if self.data.len() < end as usize {
            self.data.resize(end as usize, 0);
        }
        self.data[offset as usize..end as usize].copy_from_slice(bytes);
        Ok(None)
    }

    fn burst_request(&mut self, offset: u32) -> Packet {
        let burst = Packet::request(
            self.next_seq(),
            self.session,
            Opcode::BurstReadFile,
            offset,
            Vec::new(),
        );
        self.pending = burst.clone();
        burst
    }

    fn next_seq(&self) -> u16 {
        self.pending.seq.wrapping_add(SEQ_STEP)
    }

    fn send(&mut self, packet: Packet) -> Step {
        self.pending = packet.clone();
        Step {
            send: vec![packet],
            ..Step::default()
        }
    }
}

fn open_request(seq: u16, session: u8, path: &str) -> Packet {
    let mut name = path.as_bytes().to_vec();
    name.truncate(MAX_DATA - 1);
    Packet::request(seq, session, Opcode::OpenFileRO, 0, name)
}

fn fail(request: Opcode, code: NakCode) -> Step {
    Step {
        done: Some(Err(FtpError::Nak { request, code })),
        ..Step::default()
    }
}

#[cfg(test)]
pub(crate) mod tests;
