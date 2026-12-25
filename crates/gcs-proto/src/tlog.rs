//! `.tlog` telemetry logs, compatible with Mission Planner, QGC and MAVProxy.
//!
//! The format is a plain concatenation of records:
//!
//! ```text
//! [ u64 big-endian: Unix time in microseconds ][ one raw MAVLink frame ] …
//! ```
//! (pymavlink `mavutil.mavlogfile`, which also wrote the fixtures in
//! `tests/fixtures/`.)

use std::io::{self, BufRead, Read, Write};

use crate::frame::{FrameError, RawFrame, STX_V1, STX_V2};

const TIMESTAMP_LEN: usize = 8;

/// Appends frames to a `.tlog`.
#[derive(Debug)]
pub struct TlogWriter<W: Write> {
    out: W,
    bytes_written: u64,
}

impl<W: Write> TlogWriter<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            bytes_written: 0,
        }
    }

    pub fn write_frame(&mut self, unix_time_us: u64, frame: &RawFrame) -> io::Result<()> {
        self.out.write_all(&unix_time_us.to_be_bytes())?;
        self.out.write_all(frame.bytes())?;
        self.bytes_written += (TIMESTAMP_LEN + frame.bytes().len()) as u64;
        Ok(())
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    pub fn into_inner(self) -> W {
        self.out
    }
}

/// One record of a `.tlog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlogRecord {
    pub unix_time_us: u64,
    pub frame: RawFrame,
}

/// Why a record could not be read.
#[derive(Debug, thiserror::Error)]
pub enum TlogError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("invalid frame at byte {offset}: {reason}")]
    BadFrame { offset: u64, reason: FrameError },
}

/// Reads records one by one, without loading the whole file.
///
/// A record whose frame fails verification is reported as an error, and
/// reading continues with the next record (the length byte still tells where
/// it ends). A bad start byte means the file is out of step; reading stops.
#[derive(Debug)]
pub struct TlogReader<R: BufRead> {
    input: R,
    offset: u64,
    done: bool,
}

impl<R: BufRead> TlogReader<R> {
    pub fn new(input: R) -> Self {
        Self {
            input,
            offset: 0,
            done: false,
        }
    }

    fn read_record(&mut self) -> Result<Option<TlogRecord>, TlogError> {
        let mut ts = [0u8; TIMESTAMP_LEN];
        if !read_exact_or_eof(&mut self.input, &mut ts)? {
            return Ok(None);
        }
        let record_offset = self.offset;
        let mut head = [0u8; 3];
        self.input.read_exact(&mut head)?;
        let (header_len, signed) = match head[0] {
            STX_V1 => (6, false),
            STX_V2 => (10, head[2] & 0x01 != 0),
            _ => {
                self.done = true;
                return Err(TlogError::BadFrame {
                    offset: record_offset,
                    reason: FrameError::BadStart,
                });
            }
        };
        let total = header_len + usize::from(head[1]) + 2 + if signed { 13 } else { 0 };
        let mut bytes = vec![0u8; total];
        bytes[..3].copy_from_slice(&head);
        self.input.read_exact(&mut bytes[3..])?;
        self.offset += (TIMESTAMP_LEN + total) as u64;
        let frame = RawFrame::parse(&bytes).map_err(|reason| TlogError::BadFrame {
            offset: record_offset + TIMESTAMP_LEN as u64,
            reason,
        })?;
        Ok(Some(TlogRecord {
            unix_time_us: u64::from_be_bytes(ts),
            frame,
        }))
    }
}

impl<R: BufRead> Iterator for TlogReader<R> {
    type Item = Result<TlogRecord, TlogError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.read_record() {
            Ok(Some(record)) => Some(Ok(record)),
            Ok(None) => None,
            Err(TlogError::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                // A truncated last record (the app was killed mid-write).
                self.done = true;
                None
            }
            Err(e) => {
                if matches!(e, TlogError::Io(_)) {
                    self.done = true;
                }
                Some(Err(e))
            }
        }
    }
}

/// Like `read_exact`, but returns `false` on a clean end of file.
fn read_exact_or_eof(input: &mut impl Read, buf: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{FrameHeader, encode};
    use mavlink::MavlinkVersion;
    use mavlink::dialects::ardupilotmega::{MavMessage, SYSTEM_TIME_DATA};

    fn frame(seq: u8) -> RawFrame {
        let msg = MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
            time_unix_usec: 1,
            time_boot_ms: u32::from(seq),
        });
        encode(
            FrameHeader {
                system_id: 1,
                component_id: 1,
                sequence: seq,
            },
            &msg,
            MavlinkVersion::V2,
        )
    }

    #[test]
    fn round_trips_records() {
        let mut writer = TlogWriter::new(Vec::new());
        for seq in 0..3u8 {
            writer
                .write_frame(1_700_000_000_000_000 + u64::from(seq), &frame(seq))
                .unwrap();
        }
        let written = writer.bytes_written();
        let bytes = writer.into_inner();
        assert_eq!(written, bytes.len() as u64);
        let records: Vec<_> = TlogReader::new(bytes.as_slice()).map(Result::unwrap).collect();
        assert_eq!(records.len(), 3);
        assert_eq!(records[2].unix_time_us, 1_700_000_000_000_002);
        assert_eq!(records[2].frame, frame(2));
    }

    #[test]
    fn stops_quietly_at_a_truncated_last_record() {
        let mut writer = TlogWriter::new(Vec::new());
        writer.write_frame(1, &frame(0)).unwrap();
        writer.write_frame(2, &frame(1)).unwrap();
        let mut bytes = writer.into_inner();
        bytes.truncate(bytes.len() - 4);
        let records: Vec<_> = TlogReader::new(bytes.as_slice()).collect();
        assert_eq!(records.len(), 1);
        assert!(records[0].is_ok());
    }

    #[test]
    fn reports_a_corrupt_frame_and_continues() {
        let mut writer = TlogWriter::new(Vec::new());
        writer.write_frame(1, &frame(0)).unwrap();
        writer.write_frame(2, &frame(1)).unwrap();
        let mut bytes = writer.into_inner();
        bytes[8 + 12] ^= 0xFF; // corrupt the first frame's payload
        let records: Vec<_> = TlogReader::new(bytes.as_slice()).collect();
        assert!(matches!(
            records[0],
            Err(TlogError::BadFrame {
                reason: FrameError::BadChecksum,
                ..
            })
        ));
        assert_eq!(records[1].as_ref().unwrap().unix_time_us, 2);
    }
}
