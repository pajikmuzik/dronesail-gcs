//! MAVLink frames as raw bytes, and an incremental splitter that cuts a byte
//! stream into checksum-verified frames.
//!
//! The router, `.tlog` recorder and forwarding outputs all work on the exact
//! bytes a vehicle sent, so frames stay raw until something needs the decoded
//! message ([`crate::codec`]).
//!
//! Wire format (<https://mavlink.io/en/guide/serialization.html>):
//!
//! ```text
//! v1: FE len seq sys comp msgid(1)          payload crc(2)
//! v2: FD len incompat compat seq sys comp msgid(3) payload crc(2) [signature(13)]
//! ```
//! The checksum is CRC-16/MCRF4XX over everything after the start byte, plus
//! the message's `CRC_EXTRA` byte, so a frame can only be verified when its
//! message id is known to our dialect.

use std::collections::HashMap;
use std::sync::OnceLock;

use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::{MavlinkVersion, Message, calculate_crc};

/// Start-of-frame marker of MAVLink 1.
pub const STX_V1: u8 = 0xFE;
/// Start-of-frame marker of MAVLink 2.
pub const STX_V2: u8 = 0xFD;
const V1_HEADER_LEN: usize = 6;
const V2_HEADER_LEN: usize = 10;
const CHECKSUM_LEN: usize = 2;
const SIGNATURE_LEN: usize = 13;
/// MAVLink 2 incompatibility flag: the frame carries a signature.
const IFLAG_SIGNED: u8 = 0x01;
/// Largest possible frame (v2, 255-byte payload, signed).
pub const MAX_FRAME_LEN: usize = V2_HEADER_LEN + 255 + CHECKSUM_LEN + SIGNATURE_LEN;

/// `CRC_EXTRA` of every message our dialect knows, built once.
///
/// `MavMessage::extra_crc` returns 0 for unknown ids, which is also a valid
/// `CRC_EXTRA`, so known ids are listed explicitly.
fn crc_extra(message_id: u32) -> Option<u8> {
    static TABLE: OnceLock<HashMap<u32, u8>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            // ardupilotmega ids are all below 2^16 (the largest are ~50000).
            (0..=u16::MAX as u32)
                .filter(|id| MavMessage::default_message_from_id(*id).is_some())
                .map(|id| (id, MavMessage::extra_crc(id)))
                .collect()
        })
        .get(&message_id)
        .copied()
}

/// One complete, checksum-verified MAVLink frame.
#[derive(Clone, PartialEq, Eq)]
pub struct RawFrame {
    bytes: Vec<u8>,
}

impl std::fmt::Debug for RawFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawFrame")
            .field("v", &self.version())
            .field("sys", &self.system_id())
            .field("comp", &self.component_id())
            .field("seq", &self.sequence())
            .field("msg", &self.message_id())
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl RawFrame {
    /// Wraps bytes that are already known to be one valid frame.
    pub(crate) fn from_verified(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// Verifies and wraps exactly one frame.
    pub fn parse(bytes: &[u8]) -> Result<Self, FrameError> {
        match check_frame(bytes) {
            Check::Frame(len) if len == bytes.len() => Ok(Self::from_verified(bytes.to_vec())),
            Check::Frame(_) | Check::NeedMore => Err(FrameError::BadLength),
            Check::Reject(reason) => Err(reason),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn version(&self) -> MavlinkVersion {
        if self.bytes[0] == STX_V2 {
            MavlinkVersion::V2
        } else {
            MavlinkVersion::V1
        }
    }

    fn is_v2(&self) -> bool {
        self.bytes[0] == STX_V2
    }

    pub fn sequence(&self) -> u8 {
        if self.is_v2() {
            self.bytes[4]
        } else {
            self.bytes[2]
        }
    }

    pub fn system_id(&self) -> u8 {
        if self.is_v2() {
            self.bytes[5]
        } else {
            self.bytes[3]
        }
    }

    pub fn component_id(&self) -> u8 {
        if self.is_v2() {
            self.bytes[6]
        } else {
            self.bytes[4]
        }
    }

    pub fn message_id(&self) -> u32 {
        if self.is_v2() {
            u32::from_le_bytes([self.bytes[7], self.bytes[8], self.bytes[9], 0])
        } else {
            u32::from(self.bytes[5])
        }
    }

    pub fn payload(&self) -> &[u8] {
        let len = usize::from(self.bytes[1]);
        let start = if self.is_v2() {
            V2_HEADER_LEN
        } else {
            V1_HEADER_LEN
        };
        &self.bytes[start..start + len]
    }

    /// The frame checksum (used by the router to tell duplicates apart).
    pub fn checksum(&self) -> u16 {
        let at = self.payload_end();
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    pub fn is_signed(&self) -> bool {
        self.is_v2() && self.bytes[2] & IFLAG_SIGNED != 0
    }

    fn payload_end(&self) -> usize {
        let start = if self.is_v2() {
            V2_HEADER_LEN
        } else {
            V1_HEADER_LEN
        };
        start + usize::from(self.bytes[1])
    }
}

/// Why bytes were not accepted as a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("not a MAVLink start byte")]
    BadStart,
    #[error("checksum mismatch")]
    BadChecksum,
    #[error("message id {0} is not in the ardupilotmega dialect")]
    UnknownMessage(u32),
    #[error("unsupported MAVLink 2 incompatibility flags {0:#04x}")]
    UnsupportedFlags(u8),
    #[error("frame length does not match its header")]
    BadLength,
}

enum Check {
    /// A valid frame of this many bytes starts at offset 0.
    Frame(usize),
    /// Could be a frame, but more bytes are needed to decide.
    NeedMore,
    Reject(FrameError),
}

/// Checks whether `buf` starts with a complete, valid frame.
fn check_frame(buf: &[u8]) -> Check {
    let Some(&stx) = buf.first() else {
        return Check::NeedMore;
    };
    let (header_len, msgid_at) = match stx {
        STX_V1 => (V1_HEADER_LEN, 5),
        STX_V2 => (V2_HEADER_LEN, 7),
        _ => return Check::Reject(FrameError::BadStart),
    };
    if buf.len() < header_len {
        return Check::NeedMore;
    }
    let mut total = header_len + usize::from(buf[1]) + CHECKSUM_LEN;
    let message_id = if stx == STX_V2 {
        let incompat = buf[2];
        if incompat & !IFLAG_SIGNED != 0 {
            return Check::Reject(FrameError::UnsupportedFlags(incompat));
        }
        if incompat & IFLAG_SIGNED != 0 {
            total += SIGNATURE_LEN;
        }
        u32::from_le_bytes([buf[msgid_at], buf[msgid_at + 1], buf[msgid_at + 2], 0])
    } else {
        u32::from(buf[msgid_at])
    };
    let Some(extra) = crc_extra(message_id) else {
        return Check::Reject(FrameError::UnknownMessage(message_id));
    };
    if buf.len() < total {
        return Check::NeedMore;
    }
    let crc_at = header_len + usize::from(buf[1]);
    let expected = calculate_crc(&buf[1..crc_at], extra);
    let actual = u16::from_le_bytes([buf[crc_at], buf[crc_at + 1]]);
    if expected == actual {
        Check::Frame(total)
    } else {
        Check::Reject(FrameError::BadChecksum)
    }
}

/// Counters of what the splitter discarded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SplitterStats {
    pub frames: u64,
    pub crc_errors: u64,
    pub unknown_messages: u64,
    /// Bytes skipped while searching for a start marker (noise, other protocols).
    pub skipped_bytes: u64,
}

/// Turns arbitrary chunks of a byte stream into frames.
///
/// Feed bytes with [`push`](Self::push) and drain frames with
/// [`next_frame`](Self::next_frame). A candidate that fails its checksum is
/// retried from its second byte, so a start marker inside garbage is not lost.
#[derive(Debug, Default)]
pub struct FrameSplitter {
    buf: Vec<u8>,
    start: usize,
    stats: SplitterStats,
}

impl FrameSplitter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, data: &[u8]) {
        // Drop consumed bytes before growing, so the buffer stays small.
        if self.start > 0 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        self.buf.extend_from_slice(data);
    }

    pub fn stats(&self) -> SplitterStats {
        self.stats
    }

    /// Returns the next complete frame, or `None` until more bytes arrive.
    pub fn next_frame(&mut self) -> Option<RawFrame> {
        loop {
            let pending = &self.buf[self.start..];
            let Some(offset) = pending.iter().position(|&b| b == STX_V1 || b == STX_V2) else {
                self.stats.skipped_bytes += pending.len() as u64;
                self.start = self.buf.len();
                return None;
            };
            self.stats.skipped_bytes += offset as u64;
            self.start += offset;
            match check_frame(&self.buf[self.start..]) {
                Check::Frame(len) => {
                    let bytes = self.buf[self.start..self.start + len].to_vec();
                    self.start += len;
                    self.stats.frames += 1;
                    return Some(RawFrame::from_verified(bytes));
                }
                Check::NeedMore => return None,
                Check::Reject(reason) => {
                    match reason {
                        FrameError::BadChecksum => self.stats.crc_errors += 1,
                        FrameError::UnknownMessage(_) => self.stats.unknown_messages += 1,
                        _ => {}
                    }
                    // Not a frame here: resume the search one byte later.
                    self.start += 1;
                    self.stats.skipped_bytes += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{FrameHeader, encode};
    use mavlink::dialects::ardupilotmega::{HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavState, MavType};

    fn heartbeat_frame(seq: u8, version: MavlinkVersion) -> RawFrame {
        let msg = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 5,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        });
        encode(
            FrameHeader {
                system_id: 1,
                component_id: 1,
                sequence: seq,
            },
            &msg,
            version,
        )
    }

    #[test]
    fn splits_frames_delivered_one_byte_at_a_time() {
        let mut stream = Vec::new();
        for seq in 0..5 {
            stream.extend_from_slice(heartbeat_frame(seq, MavlinkVersion::V2).bytes());
        }
        let mut splitter = FrameSplitter::new();
        let mut seen = Vec::new();
        for byte in stream {
            splitter.push(&[byte]);
            while let Some(frame) = splitter.next_frame() {
                seen.push(frame.sequence());
            }
        }
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
        assert_eq!(splitter.stats().skipped_bytes, 0);
    }

    #[test]
    fn handles_v1_and_v2_mixed_with_noise() {
        let mut stream = vec![0x00, 0x13, 0x37];
        stream.extend_from_slice(heartbeat_frame(1, MavlinkVersion::V1).bytes());
        stream.extend_from_slice(b"garbage");
        stream.extend_from_slice(heartbeat_frame(2, MavlinkVersion::V2).bytes());
        let mut splitter = FrameSplitter::new();
        splitter.push(&stream);
        let a = splitter.next_frame().unwrap();
        let b = splitter.next_frame().unwrap();
        assert_eq!((a.version(), a.sequence()), (MavlinkVersion::V1, 1));
        assert_eq!((b.version(), b.sequence()), (MavlinkVersion::V2, 2));
        assert!(splitter.next_frame().is_none());
        assert_eq!(splitter.stats().skipped_bytes, 3 + 7);
    }

    #[test]
    fn rejects_a_corrupted_frame_and_recovers_on_the_next() {
        let mut bad = heartbeat_frame(1, MavlinkVersion::V2).into_bytes();
        bad[12] ^= 0xFF; // flip a payload byte
        let mut stream = bad;
        stream.extend_from_slice(heartbeat_frame(2, MavlinkVersion::V2).bytes());
        let mut splitter = FrameSplitter::new();
        splitter.push(&stream);
        let frame = splitter.next_frame().unwrap();
        assert_eq!(frame.sequence(), 2);
        assert_eq!(splitter.stats().crc_errors, 1);
    }

    #[test]
    fn waits_for_the_rest_of_a_partial_frame() {
        let frame = heartbeat_frame(9, MavlinkVersion::V2);
        let (head, tail) = frame.bytes().split_at(8);
        let mut splitter = FrameSplitter::new();
        splitter.push(head);
        assert!(splitter.next_frame().is_none());
        splitter.push(tail);
        assert_eq!(splitter.next_frame().unwrap().sequence(), 9);
    }

    #[test]
    fn exposes_header_fields() {
        let frame = heartbeat_frame(42, MavlinkVersion::V2);
        assert_eq!(frame.system_id(), 1);
        assert_eq!(frame.component_id(), 1);
        assert_eq!(frame.message_id(), 0);
        assert!(!frame.is_signed());
        assert_eq!(RawFrame::parse(frame.bytes()).unwrap(), frame);
    }
}
